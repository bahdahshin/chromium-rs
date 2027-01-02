// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the translation language check. The C++ file has no unit test of
//! its own.

use super::*;

#[test]
fn plain_language_codes_are_supported() {
    assert!(TranslationV2Utils::is_supported("en"));
    assert!(TranslationV2Utils::is_supported("ja"));
    assert!(TranslationV2Utils::is_supported("fil"));
}

#[test]
fn the_language_subtag_of_a_locale_is_compared() {
    // "zh-CN" and "mni-Mtei" are in the table; their subtags are the codes.
    assert!(TranslationV2Utils::is_supported("zh"));
    assert!(TranslationV2Utils::is_supported("mni"));
    assert!(!TranslationV2Utils::is_supported("mni-Mtei"));
}

#[test]
fn unknown_empty_and_differently_cased_languages_are_not_supported() {
    assert!(!TranslationV2Utils::is_supported("xx"));
    assert!(!TranslationV2Utils::is_supported(""));
    assert!(!TranslationV2Utils::is_supported("EN"));
}

#[test]
fn deprecated_codes_are_compared_as_their_replacements() {
    // The C++ helper canonicalizes the locales: "iw" becomes "he" and "tl"
    // becomes "fil". The language that is asked about is compared as it is.
    assert!(TranslationV2Utils::is_supported("he"));
    assert!(!TranslationV2Utils::is_supported("iw"));
    assert!(TranslationV2Utils::is_supported("fil"));
    assert!(!TranslationV2Utils::is_supported("tl"));
    assert_eq!(language_subtag_using_language_tag("iw"), "he");
    assert_eq!(language_subtag_using_language_tag("tl"), "fil");
}

#[test]
fn subtag_is_the_letters_before_the_separator() {
    assert_eq!(language_subtag_using_language_tag("zh-CN"), "zh");
    assert_eq!(language_subtag_using_language_tag("sr_Latn"), "sr");
    assert_eq!(language_subtag_using_language_tag("en"), "en");
    assert_eq!(language_subtag_using_language_tag("e"), "");
    assert_eq!(language_subtag_using_language_tag("en1-US"), "");
    assert_eq!(language_subtag_using_language_tag(""), "");
}
