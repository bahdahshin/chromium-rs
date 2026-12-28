// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/readaloud/overview_response_parser.{h,cc}`.

use chromium_base::strings::{is_string_utf8, trim_ascii_whitespace};
use chromium_mojom::chrome::common::readaloud::read_aloud::{Speaker, TextSegment};
use chromium_proto::components::optimization_guide::proto::features::read_aloud_generate_text::ReadAloudGenerateTextResponse;
use chromium_proto::wire::Message;
use media_base_s10::read_aloud_constants::{
    MAX_MOJO_PAYLOAD_SIZE_BYTES, MAX_OVERVIEW_METADATA_LENGTH, MAX_TEXT_LENGTH_PER_SEGMENT,
    MAX_TEXT_SEGMENTS,
};

/// The role that maps to `Speaker::kSpeaker1`, compared without regard to ASCII
/// case.
const HOST_ROLE: &str = "Host";

/// The status of a parsed overview response.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverviewParseStatus {
    /// The response was parsed into a non-empty script.
    Ok,
    /// The payload failed to deserialize or exceeded size limits.
    #[default]
    Malformed,
    /// The response contained no speakable text.
    Empty,
}

/// The result of parsing an overview response.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedOverviewResult {
    pub status: OverviewParseStatus,
    /// Title metadata for the UI, truncated to the length cap. Set only on
    /// `Ok`.
    pub title: String,
    /// Satisfies the SetTextContent() limits. Set only on `Ok`.
    pub segments: Vec<TextSegment>,
}

/// Maps a role name to a speaker. An empty role, or "Host" in any ASCII case,
/// is `kSpeaker1`. Any other role is `kSpeaker2`.
fn speaker_for_role(role: &str) -> Speaker {
    if role.is_empty() || role.eq_ignore_ascii_case(HOST_ROLE) {
        Speaker::kSpeaker1
    } else {
        Speaker::kSpeaker2
    }
}

/// Appends a segment if it stays within the limits. Returns false if it would
/// exceed a limit, and then `segments` is unchanged.
fn append_segment(
    text: &str,
    speaker: Speaker,
    total_text_bytes: &mut usize,
    segments: &mut Vec<TextSegment>,
) -> bool {
    if segments.len() >= MAX_TEXT_SEGMENTS {
        return false;
    }
    // The limits count UTF-16 code units, as in C++.
    let utf16_len = text.encode_utf16().count();
    if utf16_len > MAX_TEXT_LENGTH_PER_SEGMENT {
        return false;
    }
    *total_text_bytes += utf16_len * std::mem::size_of::<u16>();
    if *total_text_bytes > MAX_MOJO_PAYLOAD_SIZE_BYTES {
        return false;
    }
    segments.push(TextSegment {
        segment_index: u32::try_from(segments.len()).unwrap_or(u32::MAX),
        text: text.to_owned(),
        speaker,
    });
    true
}

/// Returns the longest prefix of `input` of at most `byte_size` bytes that ends
/// with a whole character, which is not a noncharacter. Like
/// `base::TruncateUTF8ToByteSize`.
fn truncate_utf8_to_byte_size(input: &str, byte_size: usize) -> &str {
    if byte_size > input.len() {
        return input;
    }
    let mut cut = 0;
    for (start, character) in input.char_indices() {
        let end = start + character.len_utf8();
        if end > byte_size {
            break;
        }
        let mut buffer = [0u8; 4];
        if is_string_utf8(character.encode_utf8(&mut buffer).as_bytes()) {
            cut = end;
        }
    }
    input.get(..cut).unwrap_or_default()
}

/// Parses and checks the bytes of a `ReadAloudGenerateTextResponse`.
///
/// `response_bytes` is the whole payload. The caller reads a `BigBuffer` into
/// bytes first. Empty or oversized payloads, and payloads that do not parse,
/// are `Malformed`. A response without speakable text is `Empty`.
pub fn parse_and_validate_overview_response(response_bytes: &[u8]) -> ParsedOverviewResult {
    let mut result = ParsedOverviewResult::default();
    if response_bytes.is_empty() || response_bytes.len() > MAX_MOJO_PAYLOAD_SIZE_BYTES {
        result.status = OverviewParseStatus::Malformed;
        return result;
    }

    let Ok(response) = ReadAloudGenerateTextResponse::decode(response_bytes) else {
        result.status = OverviewParseStatus::Malformed;
        return result;
    };

    let mut total_text_bytes: usize = 0;
    for turn in &response.dialogue_turns {
        let trimmed_utterance = trim_ascii_whitespace(turn.utterance());
        if trimmed_utterance.is_empty() {
            continue;
        }
        let speaker = speaker_for_role(turn.speaker());
        if !append_segment(
            trimmed_utterance,
            speaker,
            &mut total_text_bytes,
            &mut result.segments,
        ) {
            result.segments.clear();
            result.status = OverviewParseStatus::Malformed;
            return result;
        }
    }

    if result.segments.is_empty() {
        result.status = OverviewParseStatus::Empty;
        return result;
    }

    let title = response.title();
    result.title = if title.len() <= MAX_OVERVIEW_METADATA_LENGTH {
        title.to_owned()
    } else {
        truncate_utf8_to_byte_size(title, MAX_OVERVIEW_METADATA_LENGTH).to_owned()
    };
    result.status = OverviewParseStatus::Ok;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::optimization_guide::proto::features::read_aloud_generate_text::DialogueTurn;

    fn add_turn(response: &mut ReadAloudGenerateTextResponse, speaker: &str, utterance: &str) {
        let mut turn = DialogueTurn::default();
        if !speaker.is_empty() {
            turn.speaker = Some(speaker.to_owned());
        }
        turn.utterance = Some(utterance.to_owned());
        response.dialogue_turns.push(turn);
    }

    fn parse(response: &ReadAloudGenerateTextResponse) -> ParsedOverviewResult {
        parse_and_validate_overview_response(&response.encode())
    }

    fn segment(index: u32, text: &str, speaker: Speaker) -> TextSegment {
        TextSegment {
            segment_index: index,
            text: text.to_owned(),
            speaker,
        }
    }

    #[test]
    fn dialogue_turns_become_segments() {
        // Build a response with a title and dialogue turns.
        let mut response = ReadAloudGenerateTextResponse {
            title: Some("Title".to_owned()),
            ..Default::default()
        };
        add_turn(&mut response, "Host", "  Hello.  ");
        add_turn(&mut response, "", ""); // Empty turn should be skipped.
        add_turn(&mut response, "Host", "\n\t"); // Whitespace-only turn should be skipped.
        add_turn(&mut response, "Reporter", "Hi.");

        let result = parse(&response);

        // Verify status is OK and title was extracted.
        assert_eq!(result.status, OverviewParseStatus::Ok);
        assert_eq!(result.title, "Title");
        // Verify non-empty turns became sequential segments with correct
        // speakers and trimmed text.
        assert_eq!(
            result.segments,
            vec![
                segment(0, "Hello.", Speaker::kSpeaker1),
                segment(1, "Hi.", Speaker::kSpeaker2),
            ]
        );
    }

    #[test]
    fn speaker_assigned_by_role() {
        // Add dialogue turns with various persona role names.
        let mut response = ReadAloudGenerateTextResponse::default();
        let roles = ["", "Host", "host", "Reporter", "Host", "Guest"];
        for role in roles {
            add_turn(&mut response, role, "Text.");
        }

        let result = parse(&response);

        assert_eq!(result.status, OverviewParseStatus::Ok);
        assert_eq!(result.segments.len(), 6);
        // "Host" (case-insensitive) or unset role maps to Speaker 1.
        assert_eq!(result.segments[0].speaker, Speaker::kSpeaker1);
        assert_eq!(result.segments[1].speaker, Speaker::kSpeaker1);
        assert_eq!(result.segments[2].speaker, Speaker::kSpeaker1);
        // Any other role (e.g. "Reporter", "Guest") maps to Speaker 2.
        assert_eq!(result.segments[3].speaker, Speaker::kSpeaker2);
        assert_eq!(result.segments[4].speaker, Speaker::kSpeaker1);
        assert_eq!(result.segments[5].speaker, Speaker::kSpeaker2);
    }

    #[test]
    fn empty_script_yields_empty_status() {
        // Response with only a title and no turns yields kEmpty.
        let mut response = ReadAloudGenerateTextResponse {
            title: Some("Overview Title".to_owned()),
            ..Default::default()
        };

        let result = parse(&response);
        assert_eq!(result.status, OverviewParseStatus::Empty);
        assert!(result.title.is_empty());

        // Turns with empty utterances are discarded; if none remain, status
        // is kEmpty.
        add_turn(&mut response, "Host", "");
        let result = parse(&response);
        assert_eq!(result.status, OverviewParseStatus::Empty);
        assert!(result.title.is_empty());
    }

    #[test]
    fn invalid_buffer_is_malformed() {
        // Empty buffer rejects as malformed.
        assert_eq!(
            parse_and_validate_overview_response(&[]).status,
            OverviewParseStatus::Malformed
        );
        // Invalid binary data rejects as malformed.
        let invalid = b"\xff\xff\xff";
        assert_eq!(
            parse_and_validate_overview_response(invalid).status,
            OverviewParseStatus::Malformed
        );
    }

    #[test]
    fn too_many_turns_is_malformed() {
        // Build a response exceeding the maximum segment limit
        // (kMaxTextSegments).
        let mut response = ReadAloudGenerateTextResponse::default();
        for _ in 0..=MAX_TEXT_SEGMENTS {
            add_turn(&mut response, "", "a");
        }

        // Reject oversized turn count as malformed to prevent memory
        // exhaustion.
        let result = parse(&response);
        assert_eq!(result.status, OverviewParseStatus::Malformed);
        assert!(result.segments.is_empty());
    }

    #[test]
    fn oversized_metadata_is_truncated() {
        // Title exceeds the metadata limit.
        let mut response = ReadAloudGenerateTextResponse {
            title: Some("a".repeat(MAX_OVERVIEW_METADATA_LENGTH + 1)),
            ..Default::default()
        };
        add_turn(&mut response, "Host", "Hello.");

        // Parser succeeds and safely truncates the oversized title to
        // kMaxOverviewMetadataLength.
        let result = parse(&response);
        assert_eq!(result.status, OverviewParseStatus::Ok);
        assert_eq!(result.title, "a".repeat(MAX_OVERVIEW_METADATA_LENGTH));
    }

    #[test]
    fn truncation_keeps_whole_characters() {
        // "é" is two bytes. A cut in the middle of it backs up to before it.
        let title = format!("{}é", "a".repeat(MAX_OVERVIEW_METADATA_LENGTH - 1));
        assert_eq!(
            truncate_utf8_to_byte_size(&title, MAX_OVERVIEW_METADATA_LENGTH),
            "a".repeat(MAX_OVERVIEW_METADATA_LENGTH - 1)
        );
        // A noncharacter is not kept. A limit beyond the length returns the
        // whole input, as in C++.
        assert_eq!(truncate_utf8_to_byte_size("ab\u{FFFE}", 5), "ab");
        assert_eq!(truncate_utf8_to_byte_size("ab\u{FFFE}", 6), "ab\u{FFFE}");
        assert_eq!(truncate_utf8_to_byte_size("abc", 10), "abc");
    }

    #[test]
    fn invalid_utf8_metadata_is_malformed() {
        // Title contains invalid UTF-8 bytes: field 2 (title), length 6.
        // Protobuf deserialization rejects invalid UTF-8 string fields as
        // malformed.
        let mut bytes = vec![0x12, 6];
        bytes.extend_from_slice(b"Title\xff");
        // A dialogue turn (field 4) with utterance "Hello." (field 2).
        bytes.extend_from_slice(&[0x22, 9, 0x12, 7]);
        bytes.extend_from_slice(b"Hello.");

        let result = parse_and_validate_overview_response(&bytes);
        assert_eq!(result.status, OverviewParseStatus::Malformed);
    }

    #[test]
    fn invalid_utf8_utterance_is_malformed() {
        // Utterance containing invalid UTF-8 bytes: a dialogue turn (field 4)
        // with utterance "a\xff" (field 2).
        let bytes = [0x22, 4, 0x12, 2, b'a', 0xff];

        // Protobuf deserialization rejects invalid UTF-8 string fields as
        // malformed.
        let result = parse_and_validate_overview_response(&bytes);
        assert_eq!(result.status, OverviewParseStatus::Malformed);
    }

    #[test]
    fn input_larger_than_64_kib_is_parsed() {
        // The C++ test checks a BigBuffer in shared memory, which this port
        // does not have. Here the payload is a plain byte slice of the same
        // size.
        let mut response = ReadAloudGenerateTextResponse::default();
        for _ in 0..3 {
            add_turn(&mut response, "", &"a".repeat(30000));
        }
        assert!(response.encode().len() > 64 * 1024);

        let result = parse(&response);
        assert_eq!(result.status, OverviewParseStatus::Ok);
        assert_eq!(result.segments.len(), 3);
    }
}
