// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::OffsetAdjuster` (`base/strings/utf_offset_string_conversions.h`), and
//! the three conversions of `base` that `url_formatter` uses with it:
//! `UTF8ToUTF16WithAdjustments`, `UnescapeAndDecodeUTF8URLComponentWithAdjustments`
//! and the unescaping that they call.
//!
//! No crate in the tree has these, so they are ported here. The offsets are
//! `usize`, and `NPOS` is `usize::MAX`, as `std::u16string::npos` is in C++.
//! The arithmetic on offsets wraps, as the `size_t` arithmetic of C++ does.

/// `std::u16string::npos`: the offset that could not be adjusted.
pub const NPOS: usize = usize::MAX;

/// `OffsetAdjuster::Adjustment`: `original_length` characters at
/// `original_offset` became `output_length` characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adjustment {
    /// Where the change starts, in the original string.
    pub original_offset: usize,
    /// How many characters the original had there.
    pub original_length: usize,
    /// How many characters the output has there.
    pub output_length: usize,
}

impl Adjustment {
    /// `Adjustment(original_offset, original_length, output_length)`.
    pub const fn new(original_offset: usize, original_length: usize, output_length: usize) -> Self {
        Self {
            original_offset,
            original_length,
            output_length,
        }
    }
}

/// `OffsetAdjuster::Adjustments`.
pub type Adjustments = Vec<Adjustment>;

/// `OffsetAdjuster::AdjustOffsets`: adjusts each offset. Offsets above `limit`
/// become [`NPOS`].
pub fn adjust_offsets(adjustments: &[Adjustment], offsets: &mut [usize], limit: usize) {
    for offset in offsets.iter_mut() {
        adjust_offset(adjustments, offset, limit);
    }
}

/// `OffsetAdjuster::AdjustOffset`. An offset inside a changed range, or above
/// `limit` after the change, becomes [`NPOS`].
pub fn adjust_offset(adjustments: &[Adjustment], offset: &mut usize, limit: usize) {
    if *offset == NPOS {
        return;
    }
    let mut original_lengths: usize = 0;
    let mut output_lengths: usize = 0;
    for adjustment in adjustments {
        if *offset <= adjustment.original_offset {
            break;
        }
        if *offset
            < adjustment
                .original_offset
                .wrapping_add(adjustment.original_length)
        {
            *offset = NPOS;
            return;
        }
        original_lengths = original_lengths.wrapping_add(adjustment.original_length);
        output_lengths = output_lengths.wrapping_add(adjustment.output_length);
    }
    *offset = offset.wrapping_add(output_lengths.wrapping_sub(original_lengths));
    if *offset > limit {
        *offset = NPOS;
    }
}

/// `OffsetAdjuster::UnadjustOffsets`: the reverse of [`adjust_offsets`].
pub fn unadjust_offsets(adjustments: &[Adjustment], offsets: &mut [usize]) {
    if adjustments.is_empty() {
        return;
    }
    for offset in offsets.iter_mut() {
        unadjust_offset(adjustments, offset);
    }
}

/// `OffsetAdjuster::UnadjustOffset`.
pub fn unadjust_offset(adjustments: &[Adjustment], offset: &mut usize) {
    if *offset == NPOS {
        return;
    }
    let mut original_lengths: usize = 0;
    let mut output_lengths: usize = 0;
    for adjustment in adjustments {
        if offset
            .wrapping_add(original_lengths)
            .wrapping_sub(output_lengths)
            <= adjustment.original_offset
        {
            break;
        }
        original_lengths = original_lengths.wrapping_add(adjustment.original_length);
        output_lengths = output_lengths.wrapping_add(adjustment.output_length);
        if offset
            .wrapping_add(original_lengths)
            .wrapping_sub(output_lengths)
            < adjustment
                .original_offset
                .wrapping_add(adjustment.original_length)
        {
            *offset = NPOS;
            return;
        }
    }
    *offset = offset.wrapping_add(original_lengths.wrapping_sub(output_lengths));
}

/// `OffsetAdjuster::MergeSequentialAdjustments`. `first` are the adjustments of
/// a first change, and `adjustments_on_adjusted_string` those of a second change
/// on its output. On return the second set is in terms of the original string.
///
/// Both sets are sorted by offset. `first` may only collapse text.
pub fn merge_sequential_adjustments(
    first_adjustments: &[Adjustment],
    adjustments_on_adjusted_string: &mut Adjustments,
) {
    let mut adjusted: Adjustments = std::mem::take(adjustments_on_adjusted_string);
    let mut adjusted_iter = 0usize;
    let mut first_iter = 0usize;
    // The number of characters that `first` removed before the current
    // adjustment, and the number it removes within the current one.
    let mut shift: usize = 0;
    let mut currently_collapsing: usize = 0;
    let mut builder: Adjustments = Vec::new();

    while adjusted_iter < adjusted.len() {
        let adjusted_offset = adjusted[adjusted_iter].original_offset;
        let adjusted_length = adjusted[adjusted_iter].original_length;
        let first = first_adjustments.get(first_iter).copied();
        if first.is_none()
            || adjusted_offset
                .wrapping_add(shift)
                .wrapping_add(adjusted_length)
                <= first.map_or(0, |f| f.original_offset)
        {
            // The whole adjustment comes before the next `first` one.
            adjusted[adjusted_iter].original_offset = adjusted_offset.wrapping_add(shift);
            shift = shift.wrapping_add(currently_collapsing);
            currently_collapsing = 0;
            builder.push(adjusted[adjusted_iter]);
            adjusted_iter += 1;
        } else if let Some(first) =
            first.filter(|f| adjusted_offset.wrapping_add(shift) > f.original_offset)
        {
            // `first` comes before this adjustment, as adjusted by `shift`.
            shift = shift.wrapping_add(first.original_length.wrapping_sub(first.output_length));
            builder.push(first);
            first_iter += 1;
        } else if let Some(first) = first {
            // `first` changed text that this adjustment then changes. The
            // collapse is added to the length of this adjustment.
            let collapse = first.original_length.wrapping_sub(first.output_length);
            adjusted[adjusted_iter].original_length = adjusted_length.wrapping_add(collapse);
            currently_collapsing = currently_collapsing.wrapping_add(collapse);
            first_iter += 1;
        }
    }
    if first_iter < first_adjustments.len() {
        builder.extend_from_slice(&first_adjustments[first_iter..]);
    }
    *adjustments_on_adjusted_string = builder;
}

/// `base::UTF8ToUTF16WithAdjustments`. Each invalid byte sequence becomes one
/// U+FFFD. `adjustments` is cleared first, and it gets an entry for each change
/// in length. Returns `false` if the input was not valid UTF-8.
pub fn utf8_to_utf16_with_adjustments(
    src: &[u8],
    output: &mut Vec<u16>,
    adjustments: Option<&mut Adjustments>,
) -> bool {
    output.clear();
    let mut local = Adjustments::new();
    let mut success = true;
    let mut i = 0usize;
    while i < src.len() {
        let original_i = i;
        let chars_written;
        match read_unicode_character(src, i) {
            Some((code_point, last)) => {
                i = last;
                chars_written = push_code_point(output, code_point);
            }
            None => {
                let consumed = invalid_sequence_length(src, i);
                i = i + consumed - 1;
                chars_written = push_code_point(output, 0xFFFD);
                success = false;
            }
        }
        let consumed_len = i - original_i + 1;
        if consumed_len != chars_written {
            local.push(Adjustment::new(original_i, consumed_len, chars_written));
        }
        i += 1;
    }
    if let Some(adjustments) = adjustments {
        adjustments.clear();
        adjustments.extend_from_slice(&local);
    }
    success
}

/// Appends `code_point` as UTF-16 and returns how many units it took.
fn push_code_point(output: &mut Vec<u16>, code_point: u32) -> usize {
    match char::from_u32(code_point) {
        Some(c) => {
            let mut buffer = [0u16; 2];
            let units = c.encode_utf16(&mut buffer);
            output.extend_from_slice(units);
            units.len()
        }
        None => {
            // Only reached for values that `read_unicode_character` refuses.
            output.push(0xFFFD);
            1
        }
    }
}

/// Decodes the UTF-8 character at `index`. Returns the code point and the index
/// of its last byte, or `None` if the sequence is not valid.
fn read_unicode_character(src: &[u8], index: usize) -> Option<(u32, usize)> {
    let lead = *src.get(index)?;
    let len = match lead {
        0x00..=0x7F => 1,
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => return None,
    };
    let bytes = src.get(index..index.checked_add(len)?)?;
    let text = std::str::from_utf8(bytes).ok()?;
    let c = text.chars().next()?;
    Some((u32::from(c), index + len - 1))
}

/// The number of bytes that an invalid sequence at `index` covers, at least 1.
fn invalid_sequence_length(src: &[u8], index: usize) -> usize {
    let rest = src.get(index..).unwrap_or_default();
    match std::str::from_utf8(rest) {
        Ok(_) => rest.len().max(1),
        Err(error) => error.error_len().unwrap_or(rest.len()).max(1),
    }
}

/// `base::UnescapeAndDecodeUTF8URLComponentWithAdjustments`: unescapes `text`
/// with `rules`, and decodes the result as UTF-8. If that is not valid UTF-8,
/// the escaped text is decoded instead.
pub fn unescape_and_decode_utf8_url_component_with_adjustments(
    text: &[u8],
    rules: u32,
    adjustments: Option<&mut Adjustments>,
) -> Vec<u16> {
    let mut unescape_adjustments = Adjustments::new();
    let unescaped = unescape_url_with_adjustments(text, rules, Some(&mut unescape_adjustments));
    let mut result = Vec::new();
    match adjustments {
        Some(adjustments) => {
            if utf8_to_utf16_with_adjustments(&unescaped, &mut result, Some(&mut *adjustments)) {
                merge_sequential_adjustments(&unescape_adjustments, adjustments);
                return result;
            }
            utf8_to_utf16_with_adjustments(text, &mut result, Some(&mut *adjustments));
        }
        None => {
            if utf8_to_utf16_with_adjustments(&unescaped, &mut result, None) {
                return result;
            }
            utf8_to_utf16_with_adjustments(text, &mut result, None);
        }
    }
    result
}

/// `UnescapeURLWithAdjustmentsImpl`: unescapes the `%XX` sequences of `text`
/// that `rules` allow. The result is bytes, which may not be UTF-8.
pub fn unescape_url_with_adjustments(
    text: &[u8],
    rules: u32,
    adjustments: Option<&mut Adjustments>,
) -> Vec<u8> {
    let mut local = Adjustments::new();
    if rules == chromium_base::escape::unescape_rule::NONE {
        if let Some(adjustments) = adjustments {
            adjustments.clear();
        }
        return text.to_vec();
    }
    let mut result = Vec::with_capacity(text.len());
    let mut i = 0usize;
    while i < text.len() {
        match unescape_utf8_character_at_index(text, i) {
            None => {
                if let Some(byte) = unescape_unsigned_byte_at_index(text, i) {
                    result.push(byte);
                    local.push(Adjustment::new(i, 3, 1));
                    i += 3;
                    continue;
                }
                // Not escaped: copy the byte, or a space for '+' with
                // REPLACE_PLUS_WITH_SPACE.
                let byte = text[i];
                if byte == b'+'
                    && rules & chromium_base::escape::unescape_rule::REPLACE_PLUS_WITH_SPACE != 0
                {
                    result.push(b' ');
                } else {
                    result.push(byte);
                }
                i += 1;
            }
            Some((code_point, unescaped)) => {
                if !should_unescape_code_point(rules, code_point) {
                    // Copy the escapes as they are.
                    let escaped_len = 3 * unescaped.len();
                    let end = (i + escaped_len).min(text.len());
                    result.extend_from_slice(&text[i..end]);
                    i += escaped_len;
                    continue;
                }
                result.extend_from_slice(&unescaped);
                for j in 0..unescaped.len() {
                    local.push(Adjustment::new(i + j * 3, 3, 1));
                }
                i += 3 * unescaped.len();
            }
        }
    }
    if let Some(adjustments) = adjustments {
        adjustments.clear();
        adjustments.extend_from_slice(&local);
    }
    result
}

/// `UnescapeUnsignedByteAtIndex`: the byte of `%XX` at `index`.
fn unescape_unsigned_byte_at_index(text: &[u8], index: usize) -> Option<u8> {
    let end = index.checked_add(2)?;
    if end >= text.len() {
        return None;
    }
    if text[index] != b'%' {
        return None;
    }
    let high = char::from(text[index + 1]).to_digit(16)?;
    let low = char::from(text[index + 2]).to_digit(16)?;
    u8::try_from(high * 16 + low).ok()
}

/// `UnescapeUTF8CharacterAtIndex`: the code point of the UTF-8 character that
/// is escaped at `index`, and its unescaped bytes.
fn unescape_utf8_character_at_index(text: &[u8], index: usize) -> Option<(u32, Vec<u8>)> {
    let mut bytes = [0u8; 4];
    bytes[0] = unescape_unsigned_byte_at_index(text, index)?;
    let mut num_bytes = 1usize;
    // A lead byte: collect the trail bytes too.
    if (0xC0..=0xF5).contains(&bytes[0]) {
        while num_bytes < bytes.len() {
            let Some(byte) = index
                .checked_add(num_bytes * 3)
                .and_then(|at| unescape_unsigned_byte_at_index(text, at))
            else {
                break;
            };
            if byte & 0xC0 != 0x80 {
                break;
            }
            bytes[num_bytes] = byte;
            num_bytes += 1;
        }
    }
    let (code_point, last) = read_unicode_character(&bytes, 0)?;
    let unescaped = bytes.get(..=last)?.to_vec();
    Some((code_point, unescaped))
}

/// `ShouldUnescapeCodePoint`: whether `code_point` may be unescaped under
/// `rules`. Unsafe characters, such as bidirectional controls, are kept escaped.
fn should_unescape_code_point(rules: u32, code_point: u32) -> bool {
    use chromium_base::escape::unescape_rule::{
        PATH_SEPARATORS, SPACES, URL_SPECIAL_CHARS_EXCEPT_PATH_SEPARATORS,
    };
    if code_point < 0x80 {
        let c = code_point as u8;
        return UNESCAPABLE.contains(&c)
            || (c == b' ' && rules & SPACES != 0)
            || ((c == b'/' || c == b'\\') && rules & PATH_SEPARATORS != 0)
            || (c > b' '
                && c != b'/'
                && c != b'\\'
                && rules & URL_SPECIAL_CHARS_EXCEPT_PATH_SEPARATORS != 0);
    }
    !matches!(
        code_point,
        0x200E
            | 0x200F
            | 0x202A..=0x202E
            | 0x061C
            | 0x2066..=0x2069
            | 0x1F50F
            | 0x1F510
            | 0x1F512
            | 0x1F513
            | 0x0085
            | 0x00A0
            | 0x00AD
            | 0x034F
            | 0x0600..=0x0605
            | 0x06DD
            | 0x070F
            | 0x08E2
            | 0x115F
            | 0x1160
            | 0x1680
            | 0x17B4
            | 0x17B5
            | 0x180B..=0x180E
            | 0x2000..=0x200D
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F..=0x2065
            | 0x206A..=0x206F
            | 0x2800
            | 0x3000
            | 0x3164
            | 0xFE00..=0xFE0F
            | 0xFEFF
            | 0xFFA0
            | 0xFFF0..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x13438
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0000..=0xE0FFF
    )
}

/// `kUrlUnescape`: the ASCII characters that are always safe to unescape.
const UNESCAPABLE: &[u8] = b"\"-0123456789<>ABCDEFGHIJKLMNOPQRSTUVWXYZ_abcdefghijklmnopqrstuvwxyz~";
