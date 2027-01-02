// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `fragment_directives_utils.rs`, from
//! `fragment_directives_utils_unittest.cc`.

use crate::fragment_directives_utils::*;
use chromium_base::value::Value;
use components_reporting_s1::fragment_directives_constants::FRAGMENT_TEXT_START_KEY;
use components_reporting_s1::text_fragment::TextFragment;
use url_s2::gurl::GURL;

/// `GURL(text)`.
fn gurl(text: &str) -> GURL {
    url_parse_s1::gurl(text)
}

/// The spec of a URL, as text. Specs are ASCII.
fn spec(url: &GURL) -> &str {
    std::str::from_utf8(url.spec()).expect("spec is ASCII")
}

#[test]
fn text_fragments_utils_test_split_url_text_fragment_directive_no_delimiter() {
    let mut webpage_url = GURL::default();
    let mut highlight_directive = Vec::new();
    let url = "https://www.example.com/hello/";
    assert!(!split_url_text_fragment_directive(
        url.as_bytes(),
        &mut webpage_url,
        &mut highlight_directive
    ));
    assert!(spec(&webpage_url).is_empty());
    assert!(highlight_directive.is_empty());
}

#[test]
fn text_fragments_utils_test_split_url_text_fragment_directive_normal_url_with_fragment() {
    let mut webpage_url = GURL::default();
    let mut highlight_directive = Vec::new();
    let url = "https://www.example.com/hello/#:~:text=blahblah";
    assert!(split_url_text_fragment_directive(
        url.as_bytes(),
        &mut webpage_url,
        &mut highlight_directive
    ));
    assert_eq!("https://www.example.com/hello/", spec(&webpage_url));
    assert_eq!(b"blahblah".as_slice(), highlight_directive.as_slice());
}

#[test]
fn text_fragments_utils_test_split_url_text_fragment_directive_just_fragment() {
    let mut webpage_url = GURL::default();
    let mut highlight_directive = Vec::new();
    let url = "#:~:text=blueblue";
    assert!(split_url_text_fragment_directive(
        url.as_bytes(),
        &mut webpage_url,
        &mut highlight_directive
    ));
    assert_eq!("", spec(&webpage_url));
    assert_eq!(b"blueblue".as_slice(), highlight_directive.as_slice());
}

#[test]
fn text_fragments_utils_test_split_url_text_fragment_directive_other_anchor_before_fragment() {
    let mut webpage_url = GURL::default();
    let mut highlight_directive = Vec::new();
    let url = "https://www.example.com/hello/#AnAnchor&:~:text=blahblah";
    assert!(split_url_text_fragment_directive(
        url.as_bytes(),
        &mut webpage_url,
        &mut highlight_directive
    ));
    assert_eq!(
        "https://www.example.com/hello/#AnAnchor",
        spec(&webpage_url)
    );
    assert_eq!(b"blahblah".as_slice(), highlight_directive.as_slice());
}

#[test]
fn text_fragments_utils_test_parse_text_fragments() {
    let url_with_fragment = gurl("https://www.example.com/#idFrag:~:text=text%201&text=text%202");
    let result = parse_text_fragments(&url_with_fragment);
    let list = result.as_list().expect("result is a list");
    assert_eq!(2, list.len());
    assert_eq!(
        Some("text 1"),
        list[0]
            .as_dict()
            .expect("entry is a dictionary")
            .get(FRAGMENT_TEXT_START_KEY)
            .and_then(Value::as_str)
    );
    assert_eq!(
        Some("text 2"),
        list[1]
            .as_dict()
            .expect("entry is a dictionary")
            .get(FRAGMENT_TEXT_START_KEY)
            .and_then(Value::as_str)
    );

    let url_no_fragment = gurl("www.example.com");
    let empty_result = parse_text_fragments(&url_no_fragment);
    assert_eq!(Value::Null, empty_result);
}

/// `ExtractTextFragments` with text, as the expected values are written.
fn extract(ref_string: &str) -> Vec<String> {
    extract_text_fragments(ref_string.as_bytes())
        .into_iter()
        .map(|fragment| String::from_utf8(fragment).expect("fragment is ASCII"))
        .collect()
}

#[test]
fn text_fragments_utils_test_extract_text_fragments() {
    let mut expected: Vec<String> = vec!["test1".into(), "test2".into(), "test3".into()];
    // Ensure presence/absence of a trailing & doesn't break anything.
    assert_eq!(expected, extract("#id:~:text=test1&text=test2&text=test3"));
    assert_eq!(expected, extract("#id:~:text=test1&text=test2&text=test3&"));
    // Test that empty tokens (&& or &text=&) are discarded.
    assert_eq!(
        expected,
        extract("#id:~:text=test1&&text=test2&text=&text=test3")
    );
    expected.clear();
    assert_eq!(expected, extract("#idButNoTextFragmentsHere"));
    assert_eq!(expected, extract(""));
}

#[test]
fn text_fragments_utils_test_remove_text_fragments() {
    let url_with_fragment = gurl("https://www.example.com/#idFrag:~:text=text%201&text=text%202");
    let result = remove_fragment_selector_directives(&url_with_fragment);
    assert_eq!("https://www.example.com/#idFrag", spec(&result));
}

#[test]
fn text_fragments_utils_test_remove_text_fragments_and_keep_other_directives() {
    let url_with_fragment =
        gurl("\n      https://www.example.org#:~:text=foo&lorem_directive_string");
    let url_with_fragment_removed =
        gurl("\n      https://www.example.org#:~:lorem_directive_string");
    let result = remove_fragment_selector_directives(&url_with_fragment);
    assert_eq!(spec(&url_with_fragment_removed), spec(&result));
}

#[test]
fn text_fragments_utils_test_remove_text_fragments_with_no_fragments() {
    let url_without_fragment = gurl("https://www.example.com/no_fragment");
    let result = remove_fragment_selector_directives(&url_without_fragment);
    assert_eq!("https://www.example.com/no_fragment", spec(&result));
}

#[test]
fn text_fragments_utils_test_remove_text_fragments_parameter_before_delimiter() {
    let url = gurl("https://www.example.com/?text=foo#:~:bar");
    let result = remove_fragment_selector_directives(&url);
    assert_eq!("https://www.example.com/?text=foo#:~:bar", spec(&result));
}

#[test]
fn text_fragments_utils_test_remove_text_fragments_parameter_is_substring() {
    let url = gurl("https://www.example.com/#:~:case_insensitive_text=foo");
    let result = remove_fragment_selector_directives(&url);
    assert_eq!(
        "https://www.example.com/#:~:case_insensitive_text=foo",
        spec(&result)
    );
}

#[test]
fn text_fragments_utils_test_remove_text_fragments_with_non_text_fragment() {
    let url = gurl("https://example.com/?not_a_frag_directive:~:#no_text_fragments");
    let result = remove_fragment_selector_directives(&url);
    assert_eq!(
        "https://example.com/?not_a_frag_directive:~:#no_text_fragments",
        spec(&result)
    );
}

#[test]
fn text_fragments_utils_test_remove_text_fragments_multiple_delimiters() {
    let url = gurl(
        "https://example.com/\
         ?not_a_frag_directive:~:#no_text_fragments:~:text=test,frag",
    );
    let result = remove_fragment_selector_directives(&url);
    assert_eq!(
        "https://example.com/?not_a_frag_directive:~:#no_text_fragments",
        spec(&result)
    );
}

#[test]
fn text_fragments_utils_test_append_fragment_directives_one_fragment() {
    let base_url = gurl("https://www.chromium.org");
    let test_fragment = TextFragment::new("only start");
    let created_url = append_fragment_directives(&base_url, &[test_fragment]);
    assert_eq!(
        "https://www.chromium.org/#:~:text=only%20start",
        spec(&created_url)
    );
}

#[test]
fn text_fragments_utils_test_append_fragment_directives_url_with_pound() {
    let base_url = gurl("https://www.chromium.org/#");
    let test_fragment = TextFragment::new("only start");
    let created_url = append_fragment_directives(&base_url, &[test_fragment]);
    assert_eq!(
        "https://www.chromium.org/#:~:text=only%20start",
        spec(&created_url)
    );
}

#[test]
fn text_fragments_utils_test_append_fragment_directives_url_with_pound_and_value() {
    let base_url = gurl("https://www.chromium.org/#SomeAnchor");
    let test_fragment = TextFragment::new("only start");
    let created_url = append_fragment_directives(&base_url, &[test_fragment]);
    assert_eq!(
        "https://www.chromium.org/#SomeAnchor:~:text=only%20start",
        spec(&created_url)
    );
}

#[test]
fn text_fragments_utils_test_append_fragment_directives_url_with_pound_and_existing_fragment() {
    let base_url = gurl("https://www.chromium.org/#:~:text=some%20value");
    let test_fragment = TextFragment::new("only start");
    let created_url = append_fragment_directives(&base_url, &[test_fragment]);
    assert_eq!(
        "https://www.chromium.org/#:~:text=only%20start",
        spec(&created_url)
    );
}

#[test]
fn text_fragments_utils_test_append_fragment_directives_url_with_pound_and_existing_fragment_and_anchor(
) {
    let base_url = gurl("https://www.chromium.org/#SomeAnchor:~:text=some%20value");
    let test_fragment = TextFragment::new("only start");
    let created_url = append_fragment_directives(&base_url, &[test_fragment]);
    assert_eq!(
        "https://www.chromium.org/#SomeAnchor:~:text=only%20start",
        spec(&created_url)
    );
}

#[test]
fn text_fragments_utils_test_append_fragment_directives_two_fragments() {
    let base_url = gurl("https://www.chromium.org");
    let first_test_fragment = TextFragment::new("only start");
    let second_test_fragment = TextFragment::new("only,- start #2");
    let created_url =
        append_fragment_directives(&base_url, &[first_test_fragment, second_test_fragment]);
    assert_eq!(
        "https://www.chromium.org/#:~:text=only%20start&text=only%2C%2D%20start%20%232",
        spec(&created_url)
    );
}

#[test]
fn text_fragments_utils_test_append_selectors_url_with_pound_and_existing_fragment_and_anchor() {
    let base_url = gurl("https://www.chromium.org/#SomeAnchor:~:text=some%20value");
    let test_selector = b"only%20start".to_vec();
    let created_url = append_selectors(&base_url, vec![test_selector]);
    assert_eq!(
        "https://www.chromium.org/#SomeAnchor:~:text=only%20start",
        spec(&created_url)
    );
}

#[test]
fn text_fragments_utils_test_append_selectors_two_fragments() {
    let base_url = gurl("https://www.chromium.org");
    let first_test_selector = b"only start".to_vec();
    let second_test_selector = b"only%2C%2D%20start%20%232".to_vec();
    let created_url = append_selectors(&base_url, vec![first_test_selector, second_test_selector]);
    assert_eq!(
        "https://www.chromium.org/#:~:text=only%20start&text=only%2C%2D%20start%20%232",
        spec(&created_url)
    );
}
