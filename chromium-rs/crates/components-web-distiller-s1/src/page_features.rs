// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/web_distiller/core/page_features.h` and `.cc`: the derived
//! features that the distillability model reads from a page.
//!
//! The C++ counts matches of RE2 patterns `\w+`, `\/.`, `[^\w/]` and `\d+`.
//! Those four are written out by hand here. RE2's `\w` and `\d` are ASCII only.

use chromium_base::value::{JsonOptions, Value};
use url_s2::gurl::GURL;

/// `kDerivedFeaturesCount`: the length of the vector that
/// [`calculate_derived_features`] returns.
pub const DERIVED_FEATURES_COUNT: i32 = 29;

/// `GetLastSegment`: `re.search('[^/]*\/?$', path).group(0)`.
fn get_last_segment(path: &[u8]) -> &[u8] {
    match path.len() {
        0 => path,
        // The C++ DCHECKs that this is "/".
        1 => path,
        len => match path[..len - 1].iter().rposition(|&byte| byte == b'/') {
            Some(start) => &path[start + 1..],
            None => &[],
        },
    }
}

/// `Contains(n, h)`: `h.find(n) != npos`.
fn contains(needle: &str, haystack: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

/// `EndsWith(t, s)`.
fn ends_with(tail: &str, text: &[u8]) -> bool {
    text.ends_with(tail.as_bytes())
}

/// The four patterns that the C++ counts with `CountMatches`.
#[derive(Clone, Copy)]
enum Pattern {
    /// `"\\w+"`: maximal runs of ASCII word characters.
    Word,
    /// `"\\/."`: each slash that is followed by a character other than a
    /// newline. A match consumes the character after the slash.
    SlashAndAny,
    /// `"[^\\w/]"`: each character that is not an ASCII word character and not
    /// a slash.
    NotWordOrSlash,
    /// `"\\d+"`: maximal runs of ASCII digits.
    Digit,
}

/// `CountMatches(s, p)`: the number of non-overlapping matches of `pattern`
/// in `text`, scanning from the left.
fn count_matches(text: &str, pattern: Pattern) -> i32 {
    match pattern {
        Pattern::Word => count_runs(text, |c| c.is_ascii_alphanumeric() || c == '_'),
        Pattern::Digit => count_runs(text, |c| c.is_ascii_digit()),
        Pattern::SlashAndAny => {
            let mut count = 0;
            let mut chars = text.chars();
            while let Some(c) = chars.next() {
                if c == '/' {
                    if let Some(next) = chars.next() {
                        if next != '\n' {
                            count += 1;
                        }
                    }
                }
            }
            count
        }
        Pattern::NotWordOrSlash => text
            .chars()
            .filter(|&c| !(c.is_ascii_alphanumeric() || c == '_') && c != '/')
            .count() as i32,
    }
}

/// The number of maximal runs of characters that satisfy `is_member`.
fn count_runs(text: &str, is_member: impl Fn(char) -> bool) -> i32 {
    let mut count = 0;
    let mut in_run = false;
    for c in text.chars() {
        if is_member(c) {
            if !in_run {
                count += 1;
            }
            in_run = true;
        } else {
            in_run = false;
        }
    }
    count
}

/// `GetWordCount`: `CountMatches(s, "\\w+")`.
fn word_count(text: &str) -> i32 {
    count_matches(text, Pattern::Word)
}

/// The path of the URL as text, for the regular expression counts. GURL paths
/// are canonical and normally ASCII, and any byte that is not UTF-8 counts as
/// one U+FFFD character.
fn path_text(path: &[u8]) -> std::borrow::Cow<'_, str> {
    String::from_utf8_lossy(path)
}

/// `CalculateDerivedFeatures` with the text of the page. The order of the
/// features is the order of the training pipeline, and must not change.
#[allow(clippy::too_many_arguments)]
pub fn calculate_derived_features(
    is_og_article: bool,
    url: &GURL,
    num_elements: f64,
    num_anchors: f64,
    num_forms: f64,
    inner_text: &str,
    text_content: &str,
    inner_html: &str,
) -> Vec<f64> {
    // In the training pipeline, the strings are explicitly encoded in utf-8 (as
    // they are here).
    let path = url.path();
    let path_str = path_text(path);
    let inner_text_words = word_count(inner_text);
    let text_content_words = word_count(text_content);
    let inner_html_words = word_count(inner_html);
    let inner_text_len = inner_text.len() as f64;
    let text_content_len = text_content.len() as f64;
    let inner_html_len = inner_html.len() as f64;
    let inner_html_max1 = inner_html_len.max(1.0);
    let text_content_max1 = text_content_len.max(1.0);
    let html_words_max1 = inner_html_words.max(1);
    let text_words_max1 = text_content_words.max(1);
    vec![
        // 'opengraph', opengraph,
        f64::from(is_og_article),
        // 'forum', 'forum' in path,
        f64::from(contains("forum", path)),
        // 'index', 'index' in path,
        f64::from(contains("index", path)),
        // 'view', 'view' in path,
        f64::from(contains("view", path)),
        // 'asp', '.asp' in path,
        f64::from(contains(".asp", path)),
        // 'phpbb', 'phpbb' in path,
        f64::from(contains("phpbb", path)),
        // 'php', path.endswith('.php'),
        f64::from(ends_with(".php", path)),
        // 'pathlength', len(path),
        path.len() as f64,
        // 'domain', len(path) < 2,
        f64::from(path.len() < 2),
        // 'pathcomponents', CountMatches(path, r'\/.'),
        f64::from(count_matches(&path_str, Pattern::SlashAndAny)),
        // 'slugdetector', CountMatches(path, r'[^\w/]'),
        f64::from(count_matches(&path_str, Pattern::NotWordOrSlash)),
        // 'pathnumbers', CountMatches(path, r'\d+'),
        f64::from(count_matches(&path_str, Pattern::Digit)),
        // 'lastSegmentLength', len(GetLastSegment(path)),
        get_last_segment(path).len() as f64,
        // 'formcount', numForms,
        num_forms,
        // 'anchorcount', numAnchors,
        num_anchors,
        // 'elementcount', numElements,
        num_elements,
        // 'anchorratio', float(numAnchors) / max(1, numElements),
        num_anchors / num_elements.max(1.0),
        // 'innertextlength', len(innerText),
        inner_text_len,
        // 'textcontentlength', len(textContent),
        text_content_len,
        // 'innerhtmllength', len(innerHTML),
        inner_html_len,
        // 'innertextlengthratio', float(len(innerText)) / max(1, len(innerHTML)),
        inner_text_len / inner_html_max1,
        // 'textcontentlengthratio', float(len(textContent)) / max(1, len(innerHTML)),
        text_content_len / inner_html_max1,
        // 'innertexttextcontentlengthratio',
        // float(len(innerText)) / max(1, len(textContent)),
        inner_text_len / text_content_max1,
        // 'innertextwordcount', innerTextWords,
        f64::from(inner_text_words),
        // 'textcontentwordcount', textContentWords,
        f64::from(text_content_words),
        // 'innerhtmlwordcount', innerHTMLWords,
        f64::from(inner_html_words),
        // 'innertextwordcountratio', float(innerTextWords) / max(1, innerHTMLWords),
        f64::from(inner_text_words) / f64::from(html_words_max1),
        // 'textcontentwordcountratio',
        // float(textContentWords) / max(1, innerHTMLWords),
        f64::from(text_content_words) / f64::from(html_words_max1),
        // 'innertexttextcontentwordcountratio',
        // float(innerTextWords) / max(1, textContentWords),
        f64::from(inner_text_words) / f64::from(text_words_max1),
    ]
}

/// `CalculateDerivedFeaturesFromJSON`: reads the features from a JSON dictionary
/// that holds the page as a string. Returns an empty vector if `stringified_json`
/// is not a string, is not a JSON dictionary, lacks a field, or has a URL that is
/// not valid.
pub fn calculate_derived_features_from_json(stringified_json: &Value) -> Vec<f64> {
    let Some(text) = stringified_json.as_str() else {
        return Vec::new();
    };
    let Some(Value::Dict(dict)) = Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS)
    else {
        return Vec::new();
    };

    let num_elements = dict.get("numElements").and_then(Value::as_double);
    let num_anchors = dict.get("numAnchors").and_then(Value::as_double);
    let num_forms = dict.get("numForms").and_then(Value::as_double);
    let is_og_article = dict.get("opengraph").and_then(Value::as_bool);
    let url = dict.get("url").and_then(Value::as_str);
    let inner_text = dict.get("innerText").and_then(Value::as_str);
    let text_content = dict.get("textContent").and_then(Value::as_str);
    let inner_html = dict.get("innerHTML").and_then(Value::as_str);
    let (
        Some(is_og_article),
        Some(url),
        Some(num_elements),
        Some(num_anchors),
        Some(num_forms),
        Some(inner_text),
        Some(text_content),
        Some(inner_html),
    ) = (
        is_og_article,
        url,
        num_elements,
        num_anchors,
        num_forms,
        inner_text,
        text_content,
        inner_html,
    )
    else {
        return Vec::new();
    };

    let parsed_url = url_parse_s1::gurl(url);
    if !parsed_url.is_valid() {
        return Vec::new();
    }

    calculate_derived_features(
        is_og_article,
        &parsed_url,
        num_elements,
        num_anchors,
        num_forms,
        inner_text,
        text_content,
        inner_html,
    )
}

/// The second `CalculateDerivedFeatures` overload: the counts of the page and
/// the three Moz scores, with no text.
#[allow(clippy::too_many_arguments)]
pub fn calculate_derived_features_with_moz_scores(
    open_graph: bool,
    url: &GURL,
    element_count: u32,
    anchor_count: u32,
    form_count: u32,
    moz_score: f64,
    moz_score_all_sqrt: f64,
    moz_score_all_linear: f64,
) -> Vec<f64> {
    let path = url.path();
    let path_str = path_text(path);
    vec![
        // 'opengraph', opengraph,
        f64::from(open_graph),
        // 'forum', 'forum' in path,
        f64::from(contains("forum", path)),
        // 'index', 'index' in path,
        f64::from(contains("index", path)),
        // 'search', 'search' in path,
        f64::from(contains("search", path)),
        // 'view', 'view' in path,
        f64::from(contains("view", path)),
        // 'archive', 'archive' in path,
        f64::from(contains("archive", path)),
        // 'asp', '.asp' in path,
        f64::from(contains(".asp", path)),
        // 'phpbb', 'phpbb' in path,
        f64::from(contains("phpbb", path)),
        // 'php', path.endswith('.php'),
        f64::from(ends_with(".php", path)),
        // 'pathLength', len(path),
        path.len() as f64,
        // 'domain', len(path) < 2,
        f64::from(path.len() < 2),
        // 'pathComponents', CountMatches(path, r'\/.'),
        f64::from(count_matches(&path_str, Pattern::SlashAndAny)),
        // 'slugDetector', CountMatches(path, r'[^\w/]'),
        f64::from(count_matches(&path_str, Pattern::NotWordOrSlash)),
        // 'pathNumbers', CountMatches(path, r'\d+'),
        f64::from(count_matches(&path_str, Pattern::Digit)),
        // 'lastSegmentLength', len(GetLastSegment(path)),
        get_last_segment(path).len() as f64,
        // 'formCount', numForms,
        f64::from(form_count),
        // 'anchorCount', numAnchors,
        f64::from(anchor_count),
        // 'elementCount', numElements,
        f64::from(element_count),
        // 'anchorRatio', float(numAnchors) / max(1, numElements),
        f64::from(anchor_count) / f64::from(element_count).max(1.0),
        // 'mozScore'
        moz_score,
        // 'mozScoreAllSqrt'
        moz_score_all_sqrt,
        // 'mozScoreAllLinear'
        moz_score_all_linear,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn derive_from_path(spec: &str) -> Vec<f64> {
        calculate_derived_features_with_moz_scores(
            false,
            &url_parse_s1::gurl(spec),
            0,
            0,
            0,
            0.0,
            0.0,
            0.0,
        )
    }

    fn rounded(features: &[f64]) -> Vec<i64> {
        features.iter().map(|value| value.round() as i64).collect()
    }

    #[test]
    fn test_path() {
        let derived =
            derive_from_path("http://example.com/search/view/index/the-title-of-archive.php");
        assert_eq!(
            rounded(&derived)[1..=14],
            [0, 1, 1, 1, 1, 0, 0, 1, 43, 0, 4, 4, 0, 24]
        );
    }

    #[test]
    fn test_path2() {
        let derived = derive_from_path("http://example.com/phpbb/forum123/456.asp");
        assert_eq!(
            rounded(&derived)[1..=14],
            [1, 0, 0, 0, 0, 1, 1, 0, 23, 0, 3, 1, 2, 7]
        );
    }

    #[test]
    fn test_path3() {
        let derived = derive_from_path("https://example.com/");
        assert_eq!(
            rounded(&derived)[1..=14],
            [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 1]
        );
    }

    #[test]
    fn test_path4() {
        let derived = derive_from_path("https://example.com/trailing/");
        assert_eq!(
            rounded(&derived)[1..=14],
            [0, 0, 0, 0, 0, 0, 0, 0, 10, 0, 1, 0, 0, 9]
        );
    }

    #[test]
    fn moz_overload_has_22_features() {
        let derived = calculate_derived_features_with_moz_scores(
            true,
            &url_parse_s1::gurl("https://example.com/a"),
            4,
            2,
            1,
            0.25,
            0.5,
            0.75,
        );
        assert_eq!(derived.len(), 22);
        assert_eq!(derived[0], 1.0);
        // formCount, anchorCount, elementCount, anchorRatio
        assert_eq!(derived[15..19], [1.0, 2.0, 4.0, 0.5]);
        assert_eq!(derived[19..], [0.25, 0.5, 0.75]);
    }

    #[test]
    fn text_overload_has_the_documented_count() {
        let derived = calculate_derived_features(
            false,
            &url_parse_s1::gurl("https://example.com/"),
            10.0,
            5.0,
            2.0,
            "one two",
            "one",
            "<p>one two three</p>",
        );
        assert_eq!(derived.len(), DERIVED_FEATURES_COUNT as usize);
        // anchorratio = 5 / max(1, 10)
        assert_eq!(derived[16], 0.5);
        // innertextwordcount, textcontentwordcount, innerhtmlwordcount
        assert_eq!(derived[23..26], [2.0, 1.0, 5.0]);
        // innertextwordcountratio = 2 / max(1, 5)
        assert!((derived[26] - 0.4).abs() < 1e-12);
    }

    #[test]
    fn text_overload_ratios_use_one_for_empty_denominators() {
        let derived = calculate_derived_features(
            false,
            &url_parse_s1::gurl("https://example.com/"),
            0.0,
            0.0,
            0.0,
            "abc",
            "",
            "",
        );
        // innertextlengthratio = 3 / max(1, 0)
        assert_eq!(derived[20], 3.0);
        // textcontentlengthratio = 0 / max(1, 0)
        assert_eq!(derived[21], 0.0);
        // innertexttextcontentlengthratio = 3 / max(1, 0)
        assert_eq!(derived[22], 3.0);
    }

    #[test]
    fn counts_follow_the_regular_expressions() {
        assert_eq!(count_matches("  a_1 b-c  ", Pattern::Word), 3);
        assert_eq!(count_matches("", Pattern::Word), 0);
        // "/." needs a character after the slash, and a newline does not count.
        assert_eq!(count_matches("//a/\n/x", Pattern::SlashAndAny), 2);
        assert_eq!(count_matches("a/b-c.d", Pattern::NotWordOrSlash), 2);
        assert_eq!(count_matches("a12b345", Pattern::Digit), 2);
    }

    #[test]
    fn last_segment() {
        assert_eq!(get_last_segment(b""), b"");
        assert_eq!(get_last_segment(b"/"), b"/");
        assert_eq!(get_last_segment(b"/abc"), b"abc");
        assert_eq!(get_last_segment(b"/a/"), b"a/");
        assert_eq!(get_last_segment(b"abc"), b"");
    }

    #[test]
    fn from_json_rejects_bad_input() {
        assert!(calculate_derived_features_from_json(&Value::Int(1)).is_empty());
        assert!(calculate_derived_features_from_json(&Value::from("[1, 2]")).is_empty());
        assert!(calculate_derived_features_from_json(&Value::from("{")).is_empty());
        // A field is missing.
        let missing = r#"{"numElements": 1, "numAnchors": 0, "numForms": 0,
            "opengraph": true, "url": "https://a.com/", "innerText": "",
            "textContent": ""}"#;
        assert!(calculate_derived_features_from_json(&Value::from(missing)).is_empty());
        // The URL is not valid.
        let invalid_url = r#"{"numElements": 1, "numAnchors": 0, "numForms": 0,
            "opengraph": true, "url": "", "innerText": "", "textContent": "",
            "innerHTML": ""}"#;
        assert!(calculate_derived_features_from_json(&Value::from(invalid_url)).is_empty());
    }

    #[test]
    fn from_json_reads_the_fields() {
        let json = r#"{"numElements": 4, "numAnchors": 1, "numForms": 2,
            "opengraph": false, "url": "https://a.com/x.php", "innerText": "a b",
            "textContent": "a", "innerHTML": "<b>a b</b>"}"#;
        let derived = calculate_derived_features_from_json(&Value::from(json));
        assert_eq!(derived.len(), 29);
        assert_eq!(derived[0], 0.0);
        // php
        assert_eq!(derived[6], 1.0);
        // formcount, anchorcount, elementcount
        assert_eq!(derived[13..16], [2.0, 1.0, 4.0]);
    }
}
