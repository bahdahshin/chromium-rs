// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/read_anything/read_anything_util_unittest.cc`, and
//! tests of the font and scale functions, whose expected values are read from
//! the C++.

use chromium_base::metrics::Histograms;

use crate::read_anything_util::{
    adjust_font_scale, canonicalize_ai_playback_feedback_other_text, get_supported_fonts,
    log_font_name, log_font_scale, MAX_AI_PLAYBACK_FEEDBACK_OTHER_TEXT_BYTES,
};

const MAX: usize = MAX_AI_PLAYBACK_FEEDBACK_OTHER_TEXT_BYTES;

#[test]
fn canonicalize_ai_playback_feedback_other_text_valid() {
    let mut text = "Needs \u{FFFE} clearer pacing".as_bytes().to_vec();
    assert!(canonicalize_ai_playback_feedback_other_text(&mut text));
    assert_eq!(text, "Needs \u{FFFE} clearer pacing".as_bytes());

    let mut exact_limit = vec![b'a'; MAX];
    assert!(canonicalize_ai_playback_feedback_other_text(
        &mut exact_limit
    ));
    assert_eq!(exact_limit.len(), MAX);
}

#[test]
fn canonicalize_ai_playback_feedback_other_text_sanitizes_whitespace_and_nuls() {
    let mut text = b"  Needs \0 clearer\0 pacing \n\t ".to_vec();
    assert!(!canonicalize_ai_playback_feedback_other_text(&mut text));
    assert_eq!(text, b"Needs  clearer pacing");
    assert!(canonicalize_ai_playback_feedback_other_text(&mut text));
}

#[test]
fn canonicalize_ai_playback_feedback_other_text_clears_empty_or_invalid_utf8() {
    let mut empty = Vec::new();
    assert!(!canonicalize_ai_playback_feedback_other_text(&mut empty));
    assert!(empty.is_empty());

    let mut whitespace_and_nul = b" \t\0\n ".to_vec();
    assert!(!canonicalize_ai_playback_feedback_other_text(
        &mut whitespace_and_nul
    ));
    assert!(whitespace_and_nul.is_empty());

    let mut invalid_utf8 = b"bad\xff\xfeutf8".to_vec();
    assert!(!canonicalize_ai_playback_feedback_other_text(
        &mut invalid_utf8
    ));
    assert!(invalid_utf8.is_empty());
}

#[test]
fn canonicalize_ai_playback_feedback_other_text_truncates_at_utf8_boundary() {
    // A 3-byte character (U+20AC, EURO SIGN) straddles the byte cap.
    let prefix = vec![b'a'; MAX - 1];
    let mut text = prefix.clone();
    text.extend_from_slice("\u{20AC}tail".as_bytes());
    assert!(!canonicalize_ai_playback_feedback_other_text(&mut text));
    assert_eq!(text, prefix);
    // `base::IsStringUTF8AllowingNoncharacters`.
    assert!(std::str::from_utf8(&text).is_ok());
    assert!(canonicalize_ai_playback_feedback_other_text(&mut text));

    // Trailing whitespace exposed by the truncation is trimmed too.
    let mut trailing_spaces = b"a".to_vec();
    trailing_spaces.extend(std::iter::repeat_n(b' ', MAX));
    trailing_spaces.push(b'b');
    assert!(!canonicalize_ai_playback_feedback_other_text(
        &mut trailing_spaces
    ));
    assert_eq!(trailing_spaces, b"a");
    assert!(canonicalize_ai_playback_feedback_other_text(
        &mut trailing_spaces
    ));

    // Leading whitespace is trimmed before the byte cap applies.
    let mut leading_spaces: Vec<u8> = std::iter::repeat_n(b' ', MAX).collect();
    leading_spaces.extend_from_slice(b"kept");
    assert!(!canonicalize_ai_playback_feedback_other_text(
        &mut leading_spaces
    ));
    assert_eq!(leading_spaces, b"kept");
    assert!(canonicalize_ai_playback_feedback_other_text(
        &mut leading_spaces
    ));
}

#[test]
fn canonicalize_clears_an_encoded_surrogate_as_invalid() {
    // A UTF-8 encoded surrogate is not valid UTF-8, so the text is cleared.
    let mut surrogate = b"a\xED\xA0\x80b".to_vec();
    assert!(!canonicalize_ai_playback_feedback_other_text(
        &mut surrogate
    ));
    assert!(surrogate.is_empty());
}

#[test]
fn supported_fonts_for_empty_language_offers_all() {
    assert_eq!(
        get_supported_fonts(""),
        [
            "Poppins",
            "Sans-serif",
            "Serif",
            "Comic Neue",
            "Lexend Deca",
            "EB Garamond",
            "STIX Two Text",
            "Andika",
            "Atkinson Hyperlegible Next",
        ]
    );
}

#[test]
fn supported_fonts_for_english_and_for_unknown_language() {
    assert_eq!(
        get_supported_fonts("en"),
        [
            "Poppins",
            "Sans-serif",
            "Serif",
            "Comic Neue",
            "Lexend Deca",
            "EB Garamond",
            "STIX Two Text",
            "Andika",
            "Atkinson Hyperlegible Next",
        ]
    );
    // "zz" is in none of the sets.
    assert_eq!(get_supported_fonts("zz"), ["Sans-serif", "Serif"]);
}

#[test]
fn supported_fonts_poppins_is_first_only_for_its_languages() {
    // "ja" is not in the Poppins set, and not in the sets of the other fonts.
    assert_eq!(get_supported_fonts("ja"), ["Sans-serif", "Serif"]);
    // "hi" is only in the Poppins set.
    assert_eq!(
        get_supported_fonts("hi"),
        ["Poppins", "Sans-serif", "Serif"]
    );
}

#[test]
fn adjust_font_scale_steps_and_clamps() {
    assert_eq!(adjust_font_scale(1.0, 0), 1.0);
    assert_eq!(adjust_font_scale(1.0, 1), 1.25);
    assert_eq!(adjust_font_scale(1.0, -1), 0.75);
    assert_eq!(adjust_font_scale(0.5, -1), 0.5);
    assert_eq!(adjust_font_scale(4.5, 1), 4.5);
    // 1.1 is about 2.4 steps from the minimum, which rounds to 2.
    assert_eq!(adjust_font_scale(1.1, 0), 1.0);
    // 1.2 is 2.8 steps from the minimum, which rounds to 3.
    assert_eq!(adjust_font_scale(1.2, 0), 1.25);
    assert_eq!(adjust_font_scale(1.3, 0), 1.25);
}

#[test]
fn adjust_font_scale_saturates_the_step_count() {
    assert_eq!(adjust_font_scale(1.0, i32::MAX), 4.5);
    assert_eq!(adjust_font_scale(1.0, i32::MIN), 0.5);
}

#[test]
fn log_font_name_records_known_fonts_only() {
    let histograms = Histograms::default();
    log_font_name(&histograms, "Poppins");
    log_font_name(&histograms, "Atkinson Hyperlegible Next");
    log_font_name(&histograms, "Unknown");
    assert_eq!(
        histograms.samples("Accessibility.ReadAnything.FontName"),
        vec![0, 8]
    );
}

#[test]
fn log_font_scale_records_steps() {
    let histograms = Histograms::default();
    log_font_scale(&histograms, 1.0);
    log_font_scale(&histograms, 4.5);
    assert_eq!(
        histograms.samples("Accessibility.ReadAnything.FontScale"),
        vec![2, 16]
    );
}
