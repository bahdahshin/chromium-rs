// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/url_pattern_with_wildcards`.

/// A URL pattern in which `*` matches any run of characters. The pattern is
/// split at the wildcards, and the parts must occur in the URL in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct URLPatternWithWildcards {
    // A single pattern string is split into multiple strings (each separated by
    // '*'), and stored in `split_subpatterns`.
    split_subpatterns: Vec<String>,
}

fn split_url_pattern(url_pattern: &str) -> Vec<String> {
    let mut split_subpatterns = Vec::new();
    let bytes = url_pattern.as_bytes();
    let mut search_start_pos = 0usize;
    loop {
        // Find the next '*' at or after `search_start_pos`.
        let next_wildcard_pos = bytes
            .get(search_start_pos..)
            .and_then(|rest| rest.iter().position(|&b| b == b'*'))
            .map(|offset| search_start_pos + offset);
        let Some(next_wildcard_pos) = next_wildcard_pos else {
            // Add rest of the `url_pattern`, and return.
            split_subpatterns.push(lossy_slice(bytes, search_start_pos));
            return split_subpatterns;
        };
        if next_wildcard_pos == search_start_pos {
            // Skip empty subpatterns. This catches any explicit wildcards at the
            // front and back, as well as repeated consecutive wildcards.
            search_start_pos += 1;
            continue;
        }
        // Add the subpattern from `search_start_pos` (inclusive) to
        // `next_wildcard_pos` (not inclusive).
        split_subpatterns.push(lossy_range(bytes, search_start_pos, next_wildcard_pos));
        search_start_pos = next_wildcard_pos + 1;
    }
}

fn lossy_slice(bytes: &[u8], start: usize) -> String {
    lossy_range(bytes, start, bytes.len())
}

fn lossy_range(bytes: &[u8], start: usize, end: usize) -> String {
    String::from_utf8_lossy(bytes.get(start..end).unwrap_or_default()).into_owned()
}

impl URLPatternWithWildcards {
    /// Creates a pattern from `url_pattern`. The C++ DCHECKs that the pattern
    /// is not empty; this port accepts any input.
    pub fn new(url_pattern: &str) -> Self {
        Self {
            split_subpatterns: split_url_pattern(url_pattern),
        }
    }

    /// Returns true if `url_string` matches this pattern.
    ///
    /// Example: if the subpatterns are {"example.com", "foo"}, and the URL is
    /// example.com/pages/foo.jpg, then "example.com" is searched from index 0,
    /// and "foo" is searched from the index after the first match.
    pub fn matches(&self, url_string: &str) -> bool {
        let mut search_start_pos = 0usize;
        for subpattern in &self.split_subpatterns {
            // Each subpattern must occur after the previous one.
            let Some(found) = url_string
                .get(search_start_pos..)
                .and_then(|rest| rest.find(subpattern.as_str()))
            else {
                return false;
            };
            // Move the search position for the next subpattern to be after
            // where `subpattern` ends in `url_string`.
            search_start_pos += found + subpattern.len();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::URLPatternWithWildcards;

    fn check(pattern: &str, cases: &[(&str, bool)]) {
        let p = URLPatternWithWildcards::new(pattern);
        for (url, expected) in cases {
            assert_eq!(p.matches(url), *expected, "pattern={pattern} url={url}");
        }
    }

    #[test]
    fn one_pattern() {
        check(
            "foo.jpg",
            &[
                ("https://www.example.com/", false),
                ("https://www.example.com/foo.js", false),
                ("https://www.example.com/foo.jpg", true),
                ("https://www.example.com/pages/foo.jpg", true),
                ("https://www.example.com/foobar.jpg", false),
                ("https://www.example.com/barfoo.jpg", true),
                ("http://www.example.com/foo.jpg", true),
                ("http://www.example.com/foo.jpg?q=alpha", true),
                ("http://www.example.com/bar.jpg?q=foo.jpg", true),
                ("http://www.example.com/bar.jpg?q=foo.jpg#foo.jpg", true),
            ],
        );
    }

    #[test]
    fn one_pattern_with_one_wildcard() {
        check(
            "example.com/bar/*/foo.jpg",
            &[
                ("https://www.example.com/", false),
                ("https://www.example.com/foo.js", false),
                ("https://www.example.com/foo.jpg", false),
                ("https://www.example.com/pages/foo.jpg", false),
                ("https://www.example.com/foobar.jpg", false),
                ("https://www.example.com/barfoo.jpg", false),
                ("http://www.example.com/foo.jpg", false),
                ("http://www.example.com/foo.jpg?q=alpha", false),
                ("http://www.example.com/bar.jpg?q=foo.jpg", false),
                ("http://www.example.com/bar.jpg?q=foo.jpg#foo.jpg", false),
                ("https://www.example.com/bar/foo.jpg", false),
                ("https://www.example.com/bar/pages/foo.jpg", true),
                ("https://www.example.com/bar/main_page/foo.jpg", true),
                ("https://www.example.com/bar/pages/subpages/foo.jpg", true),
                ("https://m.example.com/bar/main_page/foo.jpg", true),
                ("https://in.example.com/bar/main_page/foo.jpg", true),
            ],
        );
    }

    #[test]
    fn one_pattern_with_one_wildcard_at_ends() {
        check(
            "*example.com/bar/*",
            &[
                ("https://www.example.com/", false),
                ("https://www.example.com/foo.js", false),
                ("https://www.example.com/foo.jpg", false),
                ("https://www.example.com/pages/foo.jpg", false),
                ("https://www.example.com/foobar.jpg", false),
                ("https://www.example.com/barfoo.jpg", false),
                ("http://www.example.com/foo.jpg", false),
                ("http://www.example.com/foo.jpg?q=alpha", false),
                ("http://www.example.com/bar.jpg?q=foo.jpg", false),
                ("http://www.example.com/bar.jpg?q=foo.jpg#foo.jpg", false),
                ("https://www.example.com/bar/foo.jpg", true),
                ("https://www.example.com/bar/pages/foo.jpg", true),
                ("https://www.example.com/bar/main_page/foo.jpg", true),
                ("https://www.example.com/bar/pages/subpages/foo.jpg", true),
                ("https://m.example.com/bar/main_page/foo.jpg", true),
                ("https://in.example.com/bar/main_page/foo.jpg", true),
            ],
        );
    }

    #[test]
    fn one_pattern_with_one_wildcard_and_scheme() {
        check(
            "https://www.example.com/bar/*/foo.jpg",
            &[
                ("https://www.example.com/", false),
                ("https://www.example.com/foo.js", false),
                ("https://www.example.com/foo.jpg", false),
                ("https://www.example.com/pages/foo.jpg", false),
                ("https://www.example.com/foobar.jpg", false),
                ("https://www.example.com/barfoo.jpg", false),
                ("http://www.example.com/foo.jpg", false),
                ("http://www.example.com/foo.jpg?q=alpha", false),
                ("http://www.example.com/bar.jpg?q=foo.jpg", false),
                ("http://www.example.com/bar.jpg?q=foo.jpg#foo.jpg", false),
                ("https://www.example.com/bar/foo.jpg", false),
                ("https://www.example.com/bar/pages/foo.jpg", true),
                ("https://www.example.com/bar/main_page/foo.jpg", true),
                ("https://www.example.com/bar/pages/subpages/foo.jpg", true),
                ("http://www.example.com/bar/pages/foo.jpg", false),
            ],
        );
    }

    #[test]
    fn one_pattern_with_multiple_wildcards() {
        check(
            "example.com/bar/*/pages/*/*.jpg",
            &[
                ("https://www.example.com/", false),
                ("https://www.example.com/foo.js", false),
                ("https://www.example.com/foo.jpg", false),
                ("https://www.example.com/pages/foo.jpg", false),
                ("https://www.example.com/foobar.jpg", false),
                ("https://www.example.com/barfoo.jpg", false),
                ("http://www.example.com/foo.jpg", false),
                ("http://www.example.com/foo.jpg?q=alpha", false),
                ("http://www.example.com/bar.jpg?q=foo.jpg", false),
                ("http://www.example.com/bar.jpg?q=foo.jpg#foo.jpg", false),
                ("https://www.example.com/bar/foo.jpg", false),
                ("https://www.example.com/bar/pages/foo.jpg", false),
                ("https://www.example.com/bar/main_page/foo.jpg", false),
                ("https://www.example.com/bar/pages/subpages/foo.jpg", false),
                (
                    "https://www.example.com/bar/main/pages/document/foo.jpg",
                    true,
                ),
                (
                    "https://www.example.com/bar/main/pages/document/foo1.jpg",
                    true,
                ),
                (
                    "https://www.example.com/bar/main/pages/document/foo1.js",
                    false,
                ),
                (
                    "https://cdn.com/pages/www.example.com/bar/document/foo.jpg",
                    false,
                ),
            ],
        );
    }

    #[test]
    fn one_pattern_with_multiple_wildcards_implicit_suffix() {
        check(
            "example.com/bar/*/pages/",
            &[
                ("https://www.example.com/", false),
                ("https://www.example.com/foo.js", false),
                ("https://www.example.com/foo.jpg", false),
                ("https://www.example.com/pages/foo.jpg", false),
                ("https://www.example.com/foobar.jpg", false),
                ("https://www.example.com/barfoo.jpg", false),
                ("http://www.example.com/foo.jpg", false),
                ("http://www.example.com/foo.jpg?q=alpha", false),
                ("http://www.example.com/bar.jpg?q=foo.jpg", false),
                ("http://www.example.com/bar.jpg?q=foo.jpg#foo.jpg", false),
                ("https://www.example.com/bar/foo.jpg", false),
                ("https://www.example.com/bar/pages/foo.jpg", false),
                ("https://www.example.com/bar/main_page/foo.jpg", false),
                ("https://www.example.com/bar/pages/subpages/foo.jpg", false),
                (
                    "https://www.example.com/bar/main/pages/document/foo.jpg",
                    true,
                ),
                (
                    "https://www.example.com/bar/main/pages/document/foo1.jpg",
                    true,
                ),
                (
                    "https://www.example.com/bar/main/pages/document/foo1.js",
                    true,
                ),
                (
                    "https://cdn.com/pages/www.example.com/bar/document/foo.jpg",
                    false,
                ),
            ],
        );
    }
}
