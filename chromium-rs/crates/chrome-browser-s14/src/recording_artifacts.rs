// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/context_hub/record_replay/recording_artifacts.{h,cc}`.
//!
//! The in-memory output of a skill recording session, and the sanitizers that
//! keep untrusted page text and URLs out of it.
//!
//! Differences from the C++:
//! - `SanitizeRecordedUrl` uses the URL parser of `url-parse-s1`, as the
//!   `GURL` of this crate needs a parser value.
//! - `SanitizeRecordedText` takes bytes. Invalid UTF-8 is replaced by U+FFFD,
//!   one for each maximal invalid subsequence, as `String::from_utf8_lossy`
//!   does.
//! - The whitespace and the "stripped" code points are the lists of the C++.
//! - `RecordedAction::type` is `r#type`.

use chromium_base::time::TimeDelta;
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

use crate::context_hub_mojom::SkillRecordingActionType;

/// Maximum UTF-8 byte length of a sanitized recorded URL spec.
pub const MAX_RECORDED_URL_BYTES: usize = 500;

/// Maximum UTF-8 byte length for untrusted webpage strings (accessible element
/// names and tab titles) embedded in recorded action descriptions.
pub const MAX_RECORDED_TEXT_BYTES: usize = 200;

/// `RecordingArtifacts::kMaxRecordedActions`.
pub const MAX_RECORDED_ACTIONS: usize = 1000;

/// `RecordingArtifacts::kMaxRecordedTranscripts`.
pub const MAX_RECORDED_TRANSCRIPTS: usize = 1000;

/// `WHITESPACE_ASCII_NO_CR_LF`, with CR and LF, and `WHITESPACE_UNICODE_NON_ASCII`.
fn is_unicode_whitespace(code_point: u32) -> bool {
    matches!(
        code_point,
        0x09..=0x0D
            | 0x20
            | 0x85
            | 0xA0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
    )
}

/// `base::IsUnicodeControl`: ASCII control characters and C1 controls.
fn is_unicode_control(code_point: u32) -> bool {
    code_point <= 0x1F || code_point == 0x7F || (0x80..=0x9F).contains(&code_point)
}

/// `base::IsValidCharacter`: excludes surrogates, code points above U+10FFFF
/// and the non-characters.
fn is_valid_character(code_point: u32) -> bool {
    (code_point < 0xD800)
        || ((0xE000..0xFDD0).contains(&code_point))
        || (code_point > 0xFDEF && code_point <= 0x10FFFF && (code_point & 0xFFFE) != 0xFFFE)
}

fn should_strip_recorded_code_point(code_point: u32) -> bool {
    // Strip C0/C1 control characters except Unicode whitespace, which is
    // collapsed to ASCII spaces.
    if is_unicode_control(code_point) && !is_unicode_whitespace(code_point) {
        return true;
    }
    // Strip soft hyphen, directional marks, zero-width / default-ignorable format
    // characters, bidi overrides/isolates, and variation selectors.
    if code_point == 0x00AD
        || code_point == 0x061C
        || code_point == 0x180E
        || (0x200B..=0x200F).contains(&code_point)
        || (0x202A..=0x202E).contains(&code_point)
        || (0x2060..=0x206F).contains(&code_point)
        || (0xFE00..=0xFE0F).contains(&code_point)
        || code_point == 0xFEFF
        || (0xFFF9..=0xFFFB).contains(&code_point)
    {
        return true;
    }
    // Strip Unicode Tag (`U+E0000..U+E007F`) and Variation Selector Supplement
    // (`U+E0100..U+E01EF`) characters.
    (0xE0000..=0xE007F).contains(&code_point) || (0xE0100..=0xE01EF).contains(&code_point)
}

/// The longest prefix of `text` that has at most `max_bytes` bytes and ends at
/// a character boundary. `base::TruncateUTF8ToByteSize`.
fn truncate_utf8_to_byte_size(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(..end).unwrap_or_default()
}

/// Removes the trailing ASCII whitespace, as `TrimWhitespaceASCII(TRIM_TRAILING)`.
fn trim_trailing_ascii_whitespace(text: &str) -> &str {
    text.trim_end_matches([' ', '\t', '\n', '\u{0B}', '\u{0C}', '\r'])
}

/// `SanitizeRecordedUrl`: the URL without credentials, query and fragment, or an
/// empty `GURL` if it should not be recorded. Paths that make the spec longer
/// than [`MAX_RECORDED_URL_BYTES`] are cleared. Origins that are still too long
/// are rejected.
pub fn sanitize_recorded_url(url: &GURL) -> GURL {
    let deps = Url::default();
    if !url.is_valid() || !url.scheme_is_http_or_https() {
        return GURL::default();
    }

    let mut replacements =
        Replacements::<u8>::new(url.spec(), url.parsed_for_possibly_invalid_spec());
    replacements.clear_username();
    replacements.clear_password();
    replacements.clear_query();
    replacements.clear_ref();
    let mut sanitized = url.replace_components(&deps, &replacements);
    if sanitized.spec().len() > MAX_RECORDED_URL_BYTES {
        let mut clear_path = Replacements::<u8>::default();
        clear_path.clear_path();
        sanitized = sanitized.replace_components(&deps, &clear_path);
        if sanitized.spec().len() > MAX_RECORDED_URL_BYTES {
            return GURL::default();
        }
    }
    sanitized
}

/// `SanitizeRecordedText`: single-line UTF-8 text with collapsed whitespace,
/// without the invisible and bidi characters, and at most `max_bytes` bytes.
/// Truncated text ends with "..." when `max_bytes` is more than 3.
pub fn sanitize_recorded_text(text: &[u8], max_bytes: usize) -> String {
    if max_bytes == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut pending_space = false;
    let mut truncated = false;
    for decoded in String::from_utf8_lossy(text).chars() {
        let code_point = if is_valid_character(u32::from(decoded)) {
            u32::from(decoded)
        } else {
            0xFFFD
        };
        if should_strip_recorded_code_point(code_point) {
            continue;
        }
        if is_unicode_whitespace(code_point) {
            if !out.is_empty() {
                pending_space = true;
            }
            continue;
        }
        let Some(character) = char::from_u32(code_point) else {
            continue;
        };
        if pending_space {
            if out.len() + 1 >= max_bytes {
                truncated = true;
                break;
            }
            out.push(' ');
            pending_space = false;
        }
        out.push(character);
        if out.len() > max_bytes {
            truncated = true;
            break;
        }
    }
    if !truncated {
        return out;
    }

    const ELLIPSIS: &str = "...";
    if max_bytes <= ELLIPSIS.len() {
        return trim_trailing_ascii_whitespace(truncate_utf8_to_byte_size(&out, max_bytes))
            .to_string();
    }
    let kept = trim_trailing_ascii_whitespace(truncate_utf8_to_byte_size(
        &out,
        max_bytes - ELLIPSIS.len(),
    ));
    format!("{kept}{ELLIPSIS}")
}

/// `RecordedAction`: one user action captured during a skill recording session.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecordedAction {
    /// The category of user interaction that occurred.
    pub r#type: SkillRecordingActionType,
    /// A human-readable summary of the action, such as "Clicked on 'Submit'".
    pub description: String,
    /// Time elapsed since the start of the recording session when the action
    /// occurred.
    pub timestamp: TimeDelta,
    /// Last committed URL of the observed tab when the action occurred.
    pub current_url: GURL,
    /// The JPEG bytes of the viewport screenshot, or empty if the capture was
    /// unavailable or did not complete before the session ended.
    pub screenshot_jpeg_bytes: Vec<u8>,
    /// True while an asynchronous viewport screenshot capture is in flight.
    pub is_loading_screenshot: bool,
}

impl RecordedAction {
    /// `RecordedAction(type, description, timestamp)`. The URL and the
    /// screenshot are empty.
    pub fn new(
        r#type: SkillRecordingActionType,
        description: String,
        timestamp: TimeDelta,
    ) -> Self {
        Self {
            r#type,
            description,
            timestamp,
            ..Self::default()
        }
    }
}

/// `RecordedTranscript`: a finalized voice transcript segment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecordedTranscript {
    /// Transcribed text of the voice segment.
    pub text: String,
    /// Time elapsed since the start of the recording session when the voice
    /// segment began.
    pub timestamp: TimeDelta,
}

impl RecordedTranscript {
    /// `RecordedTranscript(text, timestamp)`.
    pub fn new(text: String, timestamp: TimeDelta) -> Self {
        Self { text, timestamp }
    }
}

/// `RecordingArtifacts`: the output of a skill recording session.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecordingArtifacts {
    /// Recorded user actions in chronological order.
    pub actions: Vec<RecordedAction>,
    /// Recorded finalized voice transcript segments in chronological order.
    pub transcripts: Vec<RecordedTranscript>,
}

/// `CompiledSkillParameter`: a workflow parameter parsed from a
/// `RecordReplayResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompiledSkillParameter {
    pub name: String,
    pub description: String,
    pub default_value: String,
}

impl CompiledSkillParameter {
    /// `CompiledSkillParameter(name, description, default_value)`.
    pub fn new(name: String, description: String, default_value: String) -> Self {
        Self {
            name,
            description,
            default_value,
        }
    }
}

/// `CompiledSkillFollowupQuestion`: a follow-up question with selectable
/// response options.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompiledSkillFollowupQuestion {
    pub question: String,
    pub options: Vec<String>,
}

impl CompiledSkillFollowupQuestion {
    /// `CompiledSkillFollowupQuestion(question, options)`.
    pub fn new(question: String, options: Vec<String>) -> Self {
        Self { question, options }
    }
}

/// `GeneratedSkill`: a skill compilation result returned by MES.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GeneratedSkill {
    pub skill_instructions: String,
    pub parameters: Vec<CompiledSkillParameter>,
    pub followup_questions: Vec<CompiledSkillFollowupQuestion>,
}

impl GeneratedSkill {
    /// `GeneratedSkill(skill_instructions)`.
    pub fn new(skill_instructions: String) -> Self {
        Self {
            skill_instructions,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use url_parse_s1::gurl;

    use super::*;

    #[test]
    fn stores_recording_artifacts() {
        let mut artifacts = RecordingArtifacts::default();
        assert!(artifacts.actions.is_empty());

        artifacts.actions.push(RecordedAction::new(
            SkillRecordingActionType::LeftClick,
            "Clicked on 'Submit'".to_string(),
            TimeDelta::from_millis(150),
        ));
        artifacts.actions[0].current_url = gurl("https://example.com/page");
        artifacts.actions[0].screenshot_jpeg_bytes = vec![0x01, 0x02, 0x03, 0x04];
        artifacts.actions.push(RecordedAction::new(
            SkillRecordingActionType::Navigation,
            "Navigated to https://example.com/next".to_string(),
            TimeDelta::from_millis(350),
        ));

        assert_eq!(artifacts.actions.len(), 2);
        assert_eq!(
            artifacts.actions[0].r#type,
            SkillRecordingActionType::LeftClick
        );
        assert_eq!(artifacts.actions[0].description, "Clicked on 'Submit'");
        assert_eq!(artifacts.actions[0].timestamp, TimeDelta::from_millis(150));
        assert_eq!(
            artifacts.actions[0].current_url,
            gurl("https://example.com/page")
        );
        assert_eq!(
            artifacts.actions[0].screenshot_jpeg_bytes,
            vec![0x01, 0x02, 0x03, 0x04]
        );
        assert_eq!(
            artifacts.actions[1].r#type,
            SkillRecordingActionType::Navigation
        );
        assert_eq!(
            artifacts.actions[1].description,
            "Navigated to https://example.com/next"
        );
        assert_eq!(artifacts.actions[1].timestamp, TimeDelta::from_millis(350));
        assert!(artifacts.actions[1].current_url.is_empty());
        assert!(artifacts.actions[1].screenshot_jpeg_bytes.is_empty());

        assert!(artifacts.transcripts.is_empty());
        artifacts.transcripts.push(RecordedTranscript::new(
            "First click the button".to_string(),
            TimeDelta::from_millis(200),
        ));
        assert_eq!(artifacts.transcripts.len(), 1);
        assert_eq!(artifacts.transcripts[0].text, "First click the button");
        assert_eq!(
            artifacts.transcripts[0].timestamp,
            TimeDelta::from_millis(200)
        );
    }

    #[test]
    fn sanitizes_recorded_url() {
        assert!(sanitize_recorded_url(&GURL::default()).is_empty());
        assert!(sanitize_recorded_url(&gurl("chrome://settings")).is_empty());
        assert!(sanitize_recorded_url(&gurl("file:///tmp/a.html")).is_empty());
        assert_eq!(
            sanitize_recorded_url(&gurl("https://user:pass@example.com/path?token=1#frag")),
            gurl("https://example.com/path")
        );

        // Paths pushing the spec over `MAX_RECORDED_URL_BYTES` are cleared while
        // preserving origin.
        let long_path = format!("https://example.com/{}", "a".repeat(MAX_RECORDED_URL_BYTES));
        assert_eq!(
            sanitize_recorded_url(&gurl(&long_path)),
            gurl("https://example.com/")
        );

        // Origins exceeding `MAX_RECORDED_URL_BYTES` are rejected completely.
        let long_origin = format!("https://{}.com/", "a".repeat(MAX_RECORDED_URL_BYTES));
        assert!(sanitize_recorded_url(&gurl(&long_origin)).is_empty());
    }

    #[test]
    fn sanitizes_recorded_text_and_strips_invisible_and_bidi_characters() {
        // Strips zero-width (`U+200B`, `U+FEFF`), bidi override (`U+202E`), Unicode
        // Tag (`U+E0041`), variation selectors (`U+FE0F`, `U+E0100`), and C0 control
        // (`\x07`) characters while trimming leading and trailing whitespace.
        assert_eq!(
            sanitize_recorded_text(
                "\u{FEFF}  Submit\x07\u{200B}\u{202E}\u{FE0F}\u{E0041}\u{E0100}\nOrder  "
                    .as_bytes(),
                MAX_RECORDED_TEXT_BYTES
            ),
            "Submit Order"
        );
        // Collapses `\v`, `\f`, and `U+0085` (NEL) to spaces instead of gluing words.
        assert_eq!(
            sanitize_recorded_text(
                "First\u{0B}Second\u{0C}Third\u{85}Fourth".as_bytes(),
                MAX_RECORDED_TEXT_BYTES
            ),
            "First Second Third Fourth"
        );
        // Strings consisting solely of zero-width characters sanitize to empty so
        // callers fall back to role/URL labels.
        assert_eq!(
            sanitize_recorded_text("\u{200B}\u{FEFF}".as_bytes(), MAX_RECORDED_TEXT_BYTES),
            ""
        );

        // `max_bytes` edge cases (`0`, `<= 3`, exact boundary with trailing
        // whitespace, multi-byte UTF-8 boundaries, and large input streaming
        // truncation).
        assert_eq!(sanitize_recorded_text(b"abcdef", 0), "");
        assert_eq!(sanitize_recorded_text(b"abcdef", 3), "abc");
        assert_eq!(sanitize_recorded_text(b"ab c", 3), "ab");
        assert_eq!(sanitize_recorded_text("a \u{20AC}".as_bytes(), 3), "a");
        assert_eq!(sanitize_recorded_text(b"abcdef", 5), "ab...");
        assert_eq!(sanitize_recorded_text(b"ab cdef", 6), "ab...");
        assert_eq!(sanitize_recorded_text(b"abcde   \n  ", 5), "abcde");
        assert_eq!(sanitize_recorded_text("a\u{20AC}bcd".as_bytes(), 6), "a...");
        assert_eq!(
            sanitize_recorded_text("a\u{20AC}bcde".as_bytes(), 7),
            "a\u{20AC}..."
        );
        assert_eq!(
            sanitize_recorded_text(&vec![b'x'; 10000], MAX_RECORDED_TEXT_BYTES),
            format!("{}...", "x".repeat(MAX_RECORDED_TEXT_BYTES - 3))
        );

        // Invalid UTF-8 sequences produce valid UTF-8 output.
        assert_eq!(
            sanitize_recorded_text(b"Bad\xFFSequence", MAX_RECORDED_TEXT_BYTES),
            "Bad\u{FFFD}Sequence"
        );
    }
}
