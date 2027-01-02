// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/text_selection/utf8_span_converter.{h,cc}`.
//!
//! The UTF-8 text is a byte slice, as `std::string_view` is in C++, so it
//! may hold bytes that are not valid UTF-8.

use ui_gfx_s1::range::Range;

/// `text_selection::Utf8ByteSpan`: a span of UTF-8 bytes, `start` inclusive
/// and `end` exclusive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Utf8ByteSpan {
    pub start: usize,
    pub end: usize,
}

/// Sentinel for "no UTF-16 offset", as `kInvalidOffset` in the C++.
const INVALID_OFFSET: u32 = u32::MAX;

/// `base::ReadUnicodeCharacter` on UTF-8. Reads the code point at `index`
/// and moves `index` past it. `None` if the bytes are not valid UTF-8 there.
fn read_utf8_char(text: &[u8], index: &mut usize) -> Option<u32> {
    let lead = *text.get(*index)?;
    let len = match lead {
        0x00..=0x7F => 1,
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => return None,
    };
    let chunk = text.get(*index..index.checked_add(len)?)?;
    let code_point = std::str::from_utf8(chunk).ok()?.chars().next()?;
    *index += len;
    Some(u32::from(code_point))
}

/// `base::ReadUnicodeCharacter` on UTF-16. A surrogate must be part of a
/// pair. Reads the code point at `index` and moves `index` past it.
fn read_utf16_char(text: &[u16], index: &mut usize) -> Option<u32> {
    let unit = u32::from(*text.get(*index)?);
    match unit {
        0xD800..=0xDBFF => {
            let low = u32::from(*text.get(index.checked_add(1)?)?);
            if !(0xDC00..=0xDFFF).contains(&low) {
                return None;
            }
            *index += 2;
            Some(0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00))
        }
        0xDC00..=0xDFFF => None,
        _ => {
            *index += 1;
            Some(unit)
        }
    }
}

fn invalid_ranges(count: usize) -> Vec<Range> {
    vec![Range::invalid_range(); count]
}

/// `text_selection::ConvertUtf8SpansToUtf16Ranges()`. Returns one range per
/// span, in the UTF-16 offsets of `utf16_text`. A span that does not convert
/// is `Range::invalid_range()`. If the two texts do not hold the same code
/// points, or `utf8_text` is not valid UTF-8, every entry is invalid.
pub fn convert_utf8_spans_to_utf16_ranges(
    utf16_text: &[u16],
    utf8_text: &[u8],
    utf8_spans: &[Utf8ByteSpan],
) -> Vec<Range> {
    if utf8_spans.is_empty() {
        return Vec::new();
    }
    if utf16_text.len() >= INVALID_OFFSET as usize {
        return invalid_ranges(utf8_spans.len());
    }

    // An O(1) lookup table from UTF-8 byte boundaries to UTF-16 code unit
    // offsets. Bytes inside a multi-byte sequence stay `INVALID_OFFSET`.
    let mut utf8_to_utf16 = vec![INVALID_OFFSET; utf8_text.len() + 1];
    let mut utf8_index = 0usize;
    let mut utf16_index = 0usize;
    while utf8_index < utf8_text.len() && utf16_index < utf16_text.len() {
        if let Some(slot) = utf8_to_utf16.get_mut(utf8_index) {
            // Fits in u32: the length was checked above.
            *slot = utf16_index as u32;
        }
        let (Some(utf8_cp), Some(utf16_cp)) = (
            read_utf8_char(utf8_text, &mut utf8_index),
            read_utf16_char(utf16_text, &mut utf16_index),
        ) else {
            return invalid_ranges(utf8_spans.len());
        };
        if utf8_cp != utf16_cp {
            return invalid_ranges(utf8_spans.len());
        }
    }
    if utf8_index != utf8_text.len() || utf16_index != utf16_text.len() {
        return invalid_ranges(utf8_spans.len());
    }
    if let Some(slot) = utf8_to_utf16.last_mut() {
        *slot = utf16_text.len() as u32;
    }

    utf8_spans
        .iter()
        .map(|span| {
            if span.start >= span.end || span.end > utf8_text.len() {
                return Range::invalid_range();
            }
            let start = utf8_to_utf16
                .get(span.start)
                .copied()
                .unwrap_or(INVALID_OFFSET);
            let end = utf8_to_utf16
                .get(span.end)
                .copied()
                .unwrap_or(INVALID_OFFSET);
            if start == INVALID_OFFSET || end == INVALID_OFFSET || start >= end {
                return Range::invalid_range();
            }
            Range::try_new(start as usize, end as usize).unwrap_or_else(Range::invalid_range)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn span(start: usize, end: usize) -> Utf8ByteSpan {
        Utf8ByteSpan { start, end }
    }

    fn slice_utf16(text: &[u16], range: Range) -> Vec<u16> {
        text.get(range.start()..range.end()).unwrap_or(&[]).to_vec()
    }

    #[test]
    fn handles_multibyte_and_emoji() {
        assert!(
            convert_utf8_spans_to_utf16_ranges(&utf16("180°C"), "180°C".as_bytes(), &[]).is_empty()
        );

        // Contains 3-byte CJK chars, 4-byte emoji (2 UTF-16 code units), and a
        // 2-byte degree symbol before, inside, and after candidate spans.
        let text = "🔥 東京 180°C and 3:00 PM CET!";
        let utf16_text = utf16(text);
        let utf8_text = text.as_bytes();
        let emoji_len = "🔥".len();
        let temp_start = text.find("180°C").unwrap_or(usize::MAX);
        let time_start = text.find("3:00 PM CET").unwrap_or(usize::MAX);
        assert_ne!(temp_start, usize::MAX);
        assert_ne!(time_start, usize::MAX);
        let spans = [
            span(0, emoji_len),
            span(temp_start, temp_start + "180°C".len()),
            span(time_start, time_start + "3:00 PM CET".len()),
        ];
        let ranges = convert_utf8_spans_to_utf16_ranges(&utf16_text, utf8_text, &spans);
        assert_eq!(ranges.len(), 3);
        assert_eq!(
            ranges.first().copied(),
            Some(Range::try_new(0, 2).unwrap_or_default())
        );
        assert_eq!(slice_utf16(&utf16_text, ranges[0]), utf16("🔥"));
        assert!(ranges[1].is_valid());
        assert_eq!(slice_utf16(&utf16_text, ranges[1]), utf16("180°C"));
        assert!(ranges[2].is_valid());
        assert_eq!(slice_utf16(&utf16_text, ranges[2]), utf16("3:00 PM CET"));
    }

    #[test]
    fn rejects_invalid_inputs_and_mid_codepoint_spans() {
        let invalid = Range::invalid_range();

        // An unpaired UTF-16 high surrogate: every entry is invalid.
        let unpaired_utf16 = [u16::from(b'a'), 0xD800, u16::from(b'b')];
        let unpaired_utf8 = String::from_utf16_lossy(&unpaired_utf16);
        assert_eq!(
            convert_utf8_spans_to_utf16_ranges(
                &unpaired_utf16,
                unpaired_utf8.as_bytes(),
                &[span(0, 1), span(1, 2)]
            ),
            vec![invalid, invalid]
        );

        let lone_low_utf16 = [u16::from(b'a'), 0xDC00, u16::from(b'b')];
        let lone_low_utf8 = String::from_utf16_lossy(&lone_low_utf16);
        assert_eq!(
            convert_utf8_spans_to_utf16_ranges(
                &lone_low_utf16,
                lone_low_utf8.as_bytes(),
                &[span(0, 1)]
            ),
            vec![invalid]
        );

        // Invalid UTF-8 bytes must be rejected even when the UTF-16 text
        // contains U+FFFD at the same place.
        let replacement_utf16 = [u16::from(b'a'), 0xFFFD, u16::from(b'b')];
        let invalid_utf8 = b"a\x80b";
        assert_eq!(
            convert_utf8_spans_to_utf16_ranges(&replacement_utf16, invalid_utf8, &[span(0, 1)]),
            vec![invalid]
        );

        // Mismatched or length-differing UTF-8 text gives one invalid entry
        // per span.
        assert_eq!(
            convert_utf8_spans_to_utf16_ranges(&utf16("180°C"), "999°C".as_bytes(), &[span(0, 3)]),
            vec![invalid]
        );
        assert_eq!(
            convert_utf8_spans_to_utf16_ranges(&utf16("180°C"), "180°".as_bytes(), &[span(0, 3)]),
            vec![invalid]
        );
        assert_eq!(
            convert_utf8_spans_to_utf16_ranges(&utf16("180°"), "180°C".as_bytes(), &[span(0, 3)]),
            vec![invalid]
        );

        // Invalid, reversed, out-of-bounds, or mid-codepoint spans are
        // invalid, while valid siblings still convert.
        let utf16_text = utf16("🔥180°C");
        let text = "🔥180°C";
        let utf8_text = text.as_bytes();
        let temp_start = text.find("180°C").unwrap_or(usize::MAX);
        assert_eq!(temp_start, 4); // 🔥 is 4 UTF-8 bytes.
        let mixed_spans = [
            span(1, temp_start),
            span(0, 2),
            span(temp_start, temp_start),
            span(temp_start + 2, temp_start),
            span(temp_start, utf8_text.len() + 1),
            span(temp_start, utf8_text.len()),
        ];
        assert_eq!(
            convert_utf8_spans_to_utf16_ranges(&utf16_text, utf8_text, &mixed_spans),
            vec![
                invalid,
                invalid,
                invalid,
                invalid,
                invalid,
                Range::try_new(2, 7).unwrap_or_default(),
            ]
        );
    }
}
