// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/mojom/url_pattern_set_mojom_traits.{h,cc}`.
//!
//! The mojom definitions are `URLPattern { int32 valid_schemes; string pattern; }`
//! and `URLPatternSet { array<URLPattern> patterns; }`. The generated data view
//! types are not in `chromium-mojom`, so the wire form is the structs
//! [`UrlPatternData`] and [`UrlPatternSetData`], with the same fields.
//!
//! Differences from the C++: no Mojo message is encoded. The conversions
//! [`url_pattern_to_data`] and [`url_pattern_set_to_data`] give the data that the
//! C++ `StructTraits` getters give, and the `read_` functions do what the C++
//! `Read` functions do. The C++ `SerializeAndDeserialize` of the tests is a
//! conversion to the data and back.

use extensions_common_s3::url_pattern::{ParseResult, UrlPattern};
use ui_base_s4::url_pattern_set::UrlPatternSet;

/// The wire form of `extensions::mojom::URLPattern`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UrlPatternData {
    /// `valid_schemes`: the bit set of the schemes.
    pub valid_schemes: i32,
    /// The pattern as a string.
    pub pattern: String,
}

/// The wire form of `extensions::mojom::URLPatternSet`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UrlPatternSetData {
    /// The patterns, in the order of the set.
    pub patterns: Vec<UrlPatternData>,
}

/// `StructTraits<URLPatternDataView, URLPattern>::valid_schemes` and `pattern`.
pub fn url_pattern_to_data(pattern: &UrlPattern) -> UrlPatternData {
    UrlPatternData {
        valid_schemes: pattern.valid_schemes(),
        pattern: pattern.get_as_string(),
    }
}

/// `StructTraits<URLPatternSetDataView, URLPatternSet>::patterns`.
pub fn url_pattern_set_to_data(set: &UrlPatternSet) -> UrlPatternSetData {
    UrlPatternSetData {
        patterns: set.patterns().iter().map(url_pattern_to_data).collect(),
    }
}

/// `StructTraits<URLPatternDataView, URLPattern>::Read`. The pattern is parsed
/// with every scheme valid, and then the scheme set of the data is set. `None`
/// when the pattern does not parse, which rejects the whole message.
pub fn read_url_pattern(data: &UrlPatternData) -> Option<UrlPattern> {
    let mut out = UrlPattern::default();
    // The pattern must not fail to parse because of its scheme. The valid
    // schemes are set after the parsing.
    out.set_valid_schemes(UrlPattern::SCHEME_ALL);
    let result = out.parse(&data.pattern);
    out.set_valid_schemes(data.valid_schemes);
    (result == ParseResult::Success).then_some(out)
}

/// `StructTraits<URLPatternSetDataView, URLPatternSet>::Read`. `None` when a
/// pattern does not read, or when two of the patterns are the same, since the
/// set keeps one of them.
pub fn read_url_pattern_set(data: &UrlPatternSetData) -> Option<UrlPatternSet> {
    let patterns: Vec<UrlPattern> = data
        .patterns
        .iter()
        .map(read_url_pattern)
        .collect::<Option<Vec<UrlPattern>>>()?;
    let mut out = UrlPatternSet::new();
    for pattern in &patterns {
        out.add_pattern(pattern);
    }
    if patterns.len() != out.size() {
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// `SerializeAndDeserialize` of the pattern: the data, and back.
    fn round_trip_pattern(input: &UrlPattern) -> Option<UrlPattern> {
        read_url_pattern(&url_pattern_to_data(input))
    }

    fn parsed(valid_schemes: i32, text: &str) -> UrlPattern {
        let mut pattern = UrlPattern::new(valid_schemes);
        assert_eq!(ParseResult::Success, pattern.parse(text));
        pattern
    }

    #[test]
    fn basic_url_pattern() {
        let input = parsed(UrlPattern::SCHEME_HTTP, "http://*.foo:1234/bar");
        let output = round_trip_pattern(&input).expect("the pattern reads");
        assert_eq!(input, output);
        assert_eq!(input.valid_schemes(), output.valid_schemes());
        assert_eq!(input.scheme(), output.scheme());
        assert_eq!(input.host(), output.host());
        assert_eq!(input.port(), output.port());
        assert_eq!(input.path(), output.path());
        assert_eq!(input.match_all_urls(), output.match_all_urls());
        assert_eq!(input.match_subdomains(), output.match_subdomains());
        assert_eq!(input.get_as_string(), output.get_as_string());
    }

    #[test]
    fn pattern_with_invalid_scheme_keeps_its_valid_schemes() {
        // The data says that only http is valid, and the pattern is https. The
        // pattern still reads, and it keeps the valid schemes of the data.
        let data = UrlPatternData {
            valid_schemes: UrlPattern::SCHEME_HTTP,
            pattern: "https://www.google.com/foobar".to_owned(),
        };
        let output = read_url_pattern(&data).expect("the pattern reads");
        assert_eq!(UrlPattern::SCHEME_HTTP, output.valid_schemes());
    }

    #[test]
    fn unparsable_pattern_does_not_read() {
        let data = UrlPatternData {
            valid_schemes: UrlPattern::SCHEME_ALL,
            pattern: "not a pattern".to_owned(),
        };
        assert_eq!(None, read_url_pattern(&data));
    }

    #[test]
    fn empty_url_pattern_set() {
        let input = UrlPatternSet::new();
        let output = read_url_pattern_set(&url_pattern_set_to_data(&input)).expect("the set reads");
        assert!(output.is_empty());
    }

    #[test]
    fn basic_url_pattern_set() {
        let pattern1 = parsed(UrlPattern::SCHEME_ALL, "http://*.foo:1234/bar");
        let pattern2 = parsed(UrlPattern::SCHEME_HTTPS, "https://www.google.com/foobar");
        let mut input = UrlPatternSet::new();
        input.add_pattern(&pattern1);
        input.add_pattern(&pattern2);

        let output = read_url_pattern_set(&url_pattern_set_to_data(&input)).expect("the set reads");
        let expected: BTreeSet<UrlPattern> = BTreeSet::from([pattern1, pattern2]);
        assert_eq!(&expected, output.patterns());
    }

    #[test]
    fn url_pattern_set_with_a_bad_pattern_does_not_read() {
        let data = UrlPatternSetData {
            patterns: vec![UrlPatternData {
                valid_schemes: UrlPattern::SCHEME_ALL,
                pattern: "not a pattern".to_owned(),
            }],
        };
        assert_eq!(None, read_url_pattern_set(&data));
    }

    #[test]
    fn url_pattern_set_with_a_repeated_pattern_does_not_read() {
        let pattern = url_pattern_to_data(&parsed(UrlPattern::SCHEME_HTTP, "http://a.com/*"));
        let data = UrlPatternSetData {
            patterns: vec![pattern.clone(), pattern],
        };
        assert_eq!(None, read_url_pattern_set(&data));
    }
}
