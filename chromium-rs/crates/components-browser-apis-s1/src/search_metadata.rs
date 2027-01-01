// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/drive/chromeos/search_metadata.h` and its `.cc`.
//!
//! `base::i18n::FixedPatternStringSearchIgnoringCaseAndAccents` is ICU code
//! that no crate has, so [`FixedPatternSearch`] stands in for it: one search of
//! a UTF-16 text for the query, giving the first match.

use chromium_base::escape::escape_for_html;

/// `base::i18n::FixedPatternStringSearchIgnoringCaseAndAccents`.
pub trait FixedPatternSearch {
    /// `Search(text, &match_start, &match_length)`: finds the first match of
    /// the query in `text`, ignoring case and accents. Sets the start and the
    /// length of the match in UTF-16 units when it finds one.
    fn search(&self, text: &[u16], match_start: &mut usize, match_length: &mut usize) -> bool;
}

/// `AppendStringWithHighlight`: appends `original_text[start..start+length]`,
/// HTML escaped, inside `<b>` tags when `highlight` is set.
fn append_string_with_highlight(
    original_text: &[u16],
    start: usize,
    length: usize,
    highlight: bool,
    highlighted_text: &mut String,
) {
    if highlight {
        highlighted_text.push_str("<b>");
    }
    let segment = String::from_utf16_lossy(&original_text[start..start + length]);
    highlighted_text.push_str(&escape_for_html(&segment));
    if highlight {
        highlighted_text.push_str("</b>");
    }
}

/// `drive::internal::FindAndHighlight`. Finds every query in `text`. When all
/// are found, sets `highlighted_text` to the text with the matched parts in
/// `<b>` tags, the first match of each query only, and returns true.
///
/// `text` is bytes, as the `std::string` of the C++. Bytes that are not UTF-8
/// become U+FFFD before the search, as `base::UTF8ToUTF16` does.
pub fn find_and_highlight(
    text: &[u8],
    queries: &[Box<dyn FixedPatternSearch>],
    highlighted_text: &mut String,
) -> bool {
    highlighted_text.clear();

    // Check that the text matches with all queries.
    let mut match_start = 0usize;
    let mut match_length = 0usize;
    let text16: Vec<u16> = String::from_utf8_lossy(text).encode_utf16().collect();
    let mut highlights = vec![false; text16.len()];
    for query in queries {
        if !query.search(&text16, &mut match_start, &mut match_length) {
            return false;
        }
        let end = match_start + match_length;
        for highlight in &mut highlights[match_start..end] {
            *highlight = true;
        }
    }

    // Generate the highlighted text, one segment at a time.
    let mut start_current_segment = 0usize;
    for i in 0..text16.len() {
        if highlights[start_current_segment] == highlights[i] {
            continue;
        }
        append_string_with_highlight(
            &text16,
            start_current_segment,
            i - start_current_segment,
            highlights[start_current_segment],
            highlighted_text,
        );
        start_current_segment = i;
    }
    append_string_with_highlight(
        &text16,
        start_current_segment,
        text16.len() - start_current_segment,
        highlights
            .get(start_current_segment)
            .copied()
            .unwrap_or(false),
        highlighted_text,
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A query that matches the first occurrence of `needle` in ASCII case
    /// insensitive way. Accents are not handled here.
    struct AsciiSearch {
        needle: Vec<u16>,
    }

    impl AsciiSearch {
        fn from_needle(needle: &str) -> Box<dyn FixedPatternSearch> {
            Box::new(AsciiSearch {
                needle: needle.encode_utf16().collect(),
            })
        }
    }

    fn lower(unit: u16) -> u16 {
        if (b'A' as u16..=b'Z' as u16).contains(&unit) {
            unit + 32
        } else {
            unit
        }
    }

    impl FixedPatternSearch for AsciiSearch {
        fn search(&self, text: &[u16], match_start: &mut usize, match_length: &mut usize) -> bool {
            if self.needle.is_empty() || self.needle.len() > text.len() {
                return false;
            }
            for start in 0..=text.len() - self.needle.len() {
                let found = self
                    .needle
                    .iter()
                    .enumerate()
                    .all(|(i, &unit)| lower(text[start + i]) == lower(unit));
                if found {
                    *match_start = start;
                    *match_length = self.needle.len();
                    return true;
                }
            }
            false
        }
    }

    #[test]
    fn highlights_matches_and_escapes_text() {
        let queries = vec![AsciiSearch::from_needle("report")];
        let mut out = String::from("stale");
        assert!(find_and_highlight(
            b"Annual REPORT <2026>",
            &queries,
            &mut out
        ));
        assert_eq!(out, "Annual <b>REPORT</b> &lt;2026&gt;");
    }

    #[test]
    fn every_query_must_match() {
        let queries = vec![
            AsciiSearch::from_needle("report"),
            AsciiSearch::from_needle("missing"),
        ];
        let mut out = String::from("kept");
        assert!(!find_and_highlight(b"Annual report", &queries, &mut out));
        assert!(out.is_empty());
    }

    #[test]
    fn overlapping_matches_form_one_highlight() {
        let queries = vec![
            AsciiSearch::from_needle("ab"),
            AsciiSearch::from_needle("bc"),
        ];
        let mut out = String::new();
        assert!(find_and_highlight(b"xabcx", &queries, &mut out));
        assert_eq!(out, "x<b>abc</b>x");
    }

    #[test]
    fn no_queries_gives_the_plain_text() {
        let mut out = String::new();
        assert!(find_and_highlight(b"a<b", &[], &mut out));
        assert_eq!(out, "a&lt;b");
    }

    #[test]
    fn bytes_that_are_not_utf8_become_replacement_characters() {
        let mut out = String::new();
        assert!(find_and_highlight(b"a\xffb", &[], &mut out));
        assert_eq!(out, "a\u{FFFD}b");
    }

    #[test]
    fn empty_text_gives_empty_output() {
        let mut out = String::from("x");
        assert!(find_and_highlight(b"", &[], &mut out));
        assert_eq!(out, "");
    }
}
