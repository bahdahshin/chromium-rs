// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/ax_text_utils.{h,cc}`.
//!
//! The word, sentence and character boundaries and the character classes come
//! from ICU. They are the calls of [`TextBreaks`], which the caller implements
//! over ICU. The logic around them is ported as it is in the C++.
//!
//! `ActionVerbToLocalizedString` and `ActionVerbToUnlocalizedString` are
//! declared in the header but defined in no file of the source tree, so they
//! are not here.

use chromium_mojom::ui::accessibility::ax_enums::{MoveDirection, TextAffinity, TextBoundary};
use third_party_api::icu::WordSegment;

/// The ICU calls of `base::i18n::BreakIterator` (`BREAK_WORD`, `BREAK_CHARACTER`
/// and `BREAK_SENTENCE`) and of `<unicode/uchar.h>`.
///
/// Positions are UTF-16 offsets. A boundary list is ascending and, for a
/// non-empty text, starts with 0 and ends with the length of the text, as
/// `ubrk_isBoundary` reports them. An empty text has no boundaries.
pub trait TextBreaks {
    /// `BREAK_WORD`: the segments of `text`, in order, covering all of it.
    /// `None` if the iterator cannot be opened (`Init()` fails).
    fn word_segments(&self, text: &[u16]) -> Option<Vec<WordSegment>>;

    /// `BREAK_CHARACTER`: the boundaries of `text`. `None` if `Init()` fails.
    fn grapheme_boundaries(&self, text: &[u16]) -> Option<Vec<usize>>;

    /// `BREAK_SENTENCE`: the boundaries of `text`. `None` if `Init()` fails.
    fn sentence_boundaries(&self, text: &[u16]) -> Option<Vec<usize>>;

    /// `u_isprint`.
    fn is_print(&self, c: u16) -> bool;

    /// `u_ispunct`.
    fn is_punct(&self, c: u16) -> bool;

    /// `u_isalnum`.
    fn is_alnum(&self, c: u16) -> bool;

    /// `U_GET_GC_MASK(c) & U_GC_S_MASK`: a symbol.
    fn is_symbol(&self, c: u16) -> bool;
}

/// The break iterator of one call, after `Init()`. The variants are the
/// `BreakType` of the C++ and the `Init()` of the word, character and sentence
/// kinds. `Newline` stands for `BREAK_NEWLINE`, which is never asked for
/// a boundary.
enum Breaks {
    Words(Vec<WordSegment>),
    Graphemes(Vec<usize>),
    Sentences(Vec<usize>),
    Newline,
}

impl Breaks {
    /// `IsGraphemeBoundary()`.
    fn is_grapheme_boundary(&self, position: usize) -> bool {
        match self {
            Breaks::Graphemes(boundaries) => boundaries.binary_search(&position).is_ok(),
            _ => false,
        }
    }

    /// `IsSentenceBoundary()`.
    fn is_sentence_boundary(&self, position: usize) -> bool {
        match self {
            Breaks::Sentences(boundaries) => boundaries.binary_search(&position).is_ok(),
            _ => false,
        }
    }

    /// `IsStartOfWord()`: a word segment starts at `position`.
    fn is_start_of_word(&self, position: usize) -> bool {
        match self {
            Breaks::Words(segments) => segments
                .binary_search_by_key(&position, |segment| segment.start)
                .ok()
                .and_then(|index| segments.get(index))
                .is_some_and(|segment| segment.is_word),
            _ => false,
        }
    }

    /// `IsEndOfWord()`: a word segment ends at `position`.
    fn is_end_of_word(&self, position: usize) -> bool {
        match self {
            Breaks::Words(segments) => segments
                .binary_search_by_key(&position, |segment| segment.end)
                .ok()
                .and_then(|index| segments.get(index))
                .is_some_and(|segment| segment.is_word),
            _ => false,
        }
    }
}

/// `base::IsUnicodeWhitespace` on a UTF-16 unit: the set of `kWhitespaceWide`
/// in `base/strings/whitespace_constants.h`.
fn is_unicode_whitespace(c: u16) -> bool {
    matches!(
        c,
        0x0009..=0x000D
            | 0x0020
            | 0x0085
            | 0x00A0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
    )
}

/// `U16_IS_SURROGATE`.
fn is_surrogate(c: u16) -> bool {
    (0xD800..=0xDFFF).contains(&c)
}

/// `base::checked_cast<int>`: panics if the offset does not fit.
fn checked_cast_i32(value: usize) -> i32 {
    i32::try_from(value).unwrap_or_else(|_| panic!("offset {value} does not fit in an int"))
}

/// The unit at `index`. Only indices below the length are asked for.
fn unit_at(text: &[u16], index: usize) -> u16 {
    text.get(index).copied().unwrap_or(0)
}

/// Like Blink Editing, classifies UTF-16 code units rather than code points.
/// LINT.IfChange(EditingWordBreakPredicates)
fn is_editing_word_break(breaks: &dyn TextBreaks, c: u16) -> bool {
    let whitespace = c == 0x00A0 || c == u16::from(b' ') || c == 0x0A || c == 0x09;
    (breaks.is_print(c) && !whitespace)
        || is_surrogate(c)
        || c == 0x0A
        || c == 0x0D
        || c == u16::from(b'_')
}

fn is_editing_word_boundary(breaks: &dyn TextBreaks, c: u16) -> bool {
    breaks.is_punct(c) || breaks.is_symbol(c) || is_surrogate(c)
}
// LINT.ThenChange(//third_party/blink/renderer/core/editing/position_units_word.cc:EditingWordBreakPredicates)

/// `base::i18n::BreakIterator` over `text` for `boundary`, after `Init()`.
/// `None` if `Init()` fails. Kinds that C++ does not open a word, character
/// or sentence iterator for give `Newline`.
///
/// # Panics
///
/// For the kinds that `ICUBreakTypeForBoundaryType` reports with `NOTREACHED`.
fn open_breaks(breaks: &dyn TextBreaks, text: &[u16], boundary: TextBoundary) -> Option<Breaks> {
    match boundary {
        TextBoundary::kCharacter => breaks.grapheme_boundaries(text).map(Breaks::Graphemes),
        TextBoundary::kSentenceStart => breaks.sentence_boundaries(text).map(Breaks::Sentences),
        TextBoundary::kWordStart | TextBoundary::kWordStartOrEnd => {
            breaks.word_segments(text).map(Breaks::Words)
        }
        TextBoundary::kObject | TextBoundary::kLineStart | TextBoundary::kParagraphStart => {
            Some(Breaks::Newline)
        }
        _ => panic!("NOTREACHED: text boundary {boundary:?}"),
    }
}

/// Searches forwards or backwards (depending on `direction`) from
/// `start_offset` until `boundary` is found, and returns its offset. Uses the
/// line start offsets in `line_start_offsets` for `kLineStart`.
///
/// # Panics
///
/// If `boundary` is `kNone`, `start_offset` is past the end of `text`, or
/// `direction` is `kNone`, as the C++ `CHECK`s. Also for the boundaries that
/// the C++ reports with `NOTREACHED`.
pub fn find_accessible_text_boundary(
    breaks: &dyn TextBreaks,
    text: &[u16],
    line_start_offsets: &[i32],
    boundary: TextBoundary,
    start_offset: usize,
    direction: MoveDirection,
    affinity: TextAffinity,
) -> usize {
    assert_ne!(boundary, TextBoundary::kNone);
    let text_size = text.len();
    assert!(start_offset <= text_size);
    assert_ne!(direction, MoveDirection::kNone);

    let iter = match open_breaks(breaks, text, boundary) {
        Some(iter) => iter,
        // `Init()` failed.
        None => return start_offset,
    };

    if boundary == TextBoundary::kLineStart {
        if direction == MoveDirection::kForward {
            for &line_start in line_start_offsets {
                let clamped_line_start = usize::try_from(line_start.max(0)).unwrap_or(0);
                if (affinity == TextAffinity::kDownstream && clamped_line_start > start_offset)
                    || (affinity == TextAffinity::kUpstream && clamped_line_start >= start_offset)
                {
                    return clamped_line_start;
                }
            }
            return text_size;
        } else {
            for &line_start in line_start_offsets.iter().rev() {
                let line_start = usize::try_from(line_start.max(0)).unwrap_or(0);
                if (affinity == TextAffinity::kDownstream && line_start <= start_offset)
                    || (affinity == TextAffinity::kUpstream && line_start < start_offset)
                {
                    return line_start;
                }
            }
            return 0;
        }
    }

    let mut result = start_offset;
    loop {
        let forward = direction == MoveDirection::kForward;
        if forward {
            if result >= text_size {
                return text_size;
            }
        } else if result == 0 {
            return 0;
        }

        match boundary {
            TextBoundary::kLineStart => unreachable!("handled above"),
            TextBoundary::kCharacter => {
                if iter.is_grapheme_boundary(result) {
                    // Searching forward from the start offset, the next
                    // character is wanted.
                    if direction == MoveDirection::kBackward || result != start_offset {
                        return result;
                    }
                }
            }
            TextBoundary::kWordStart => {
                if iter.is_start_of_word(result) {
                    // Searching forward from the start offset, the next word
                    // is wanted.
                    if direction == MoveDirection::kBackward || result != start_offset {
                        return result;
                    }
                }
            }
            TextBoundary::kWordStartOrEnd => {
                if iter.is_start_of_word(result) {
                    // Searching forward from the start offset, the next word
                    // is wanted.
                    if direction == MoveDirection::kBackward || result != start_offset {
                        return result;
                    }
                } else if iter.is_end_of_word(result) {
                    // Searching backward from the end offset, the previous word
                    // is wanted.
                    if direction == MoveDirection::kForward || result != start_offset {
                        return result;
                    }
                }
            }
            TextBoundary::kSentenceStart => {
                if iter.is_sentence_boundary(result)
                    && (direction == MoveDirection::kBackward || result != start_offset)
                {
                    // ICU sometimes returns sentence boundaries in the whitespace
                    // between sentences. For accessibility, all whitespace at the
                    // end of a sentence belongs to it, so the boundary moves past
                    // the last whitespace, in both directions.
                    while result < text_size && is_unicode_whitespace(unit_at(text, result)) {
                        result += 1;
                    }
                    return result;
                }
            }
            TextBoundary::kParagraphStart
                if unit_at(text, if forward { result } else { result - 1 }) == u16::from(b'\n') =>
            {
                return result;
            }
            _ => {}
        }

        if direction == MoveDirection::kForward {
            result += 1;
        } else {
            result -= 1;
        }
    }
}

/// Returns the offsets of all word starts in `text`.
pub fn get_word_start_offsets(breaks: &dyn TextBreaks, text: &[u16]) -> Vec<i32> {
    let Some(segments) = breaks.word_segments(text) else {
        return Vec::new();
    };
    segments
        .iter()
        .filter(|segment| segment.is_word)
        .map(|segment| checked_cast_i32(segment.start))
        .collect()
}

/// Returns the offsets of all word ends in `text`.
pub fn get_word_end_offsets(breaks: &dyn TextBreaks, text: &[u16]) -> Vec<i32> {
    let Some(segments) = breaks.word_segments(text) else {
        return Vec::new();
    };
    segments
        .iter()
        .filter(|segment| segment.is_word)
        .map(|segment| checked_cast_i32(segment.end))
        .collect()
}

/// Appends the word starts and ends that Blink exposes for inline text.
/// Unlike ICU word ranges, these include runs of punctuation and symbols.
///
/// # Panics
///
/// If an offset does not fit in an `i32`.
pub fn compute_blink_compatible_word_boundaries(
    breaks: &dyn TextBreaks,
    text: &[u16],
    starts: &mut Vec<i32>,
    ends: &mut Vec<i32>,
) {
    // Blink omits both lists for empty and ASCII-whitespace-only inline text.
    if text
        .iter()
        .all(|&c| matches!(c, 0x20 | 0x09 | 0x0A | 0x0B | 0x0C | 0x0D))
    {
        return;
    }
    let length = checked_cast_i32(text.len());
    let Some(segments) = breaks.word_segments(text) else {
        return;
    };

    // The start of the run that is being grown, if any.
    let mut start: Option<i32> = None;
    for segment in &segments {
        let i = segment.start;
        let c = unit_at(text, i);
        if is_editing_word_boundary(breaks, c) {
            // Editing groups consecutive punctuation, symbols and surrogate
            // pairs.
            if i != 0 {
                let previous = unit_at(text, i - 1);
                if !breaks.is_alnum(previous) && is_editing_word_break(breaks, previous) {
                    continue;
                }
            }
        } else if !is_editing_word_break(breaks, c) {
            if i != 0 {
                let previous = unit_at(text, i - 1);
                if is_editing_word_break(breaks, previous)
                    || is_editing_word_boundary(breaks, previous)
                {
                    finish_run(&mut start, checked_cast_i32(i), starts, ends);
                }
            }
            continue;
        }
        let offset = checked_cast_i32(i);
        finish_run(&mut start, offset, starts, ends);
        start = Some(offset);
    }
    finish_run(&mut start, length, starts, ends);
}

/// Ends the run that started at `start`, if there is one, at `end`.
fn finish_run(start: &mut Option<i32>, end: i32, starts: &mut Vec<i32>, ends: &mut Vec<i32>) {
    if let Some(run_start) = start.take() {
        starts.push(run_start);
        ends.push(end);
    }
}

/// Appends the ICU word ranges used for generic computed AX attributes.
///
/// # Panics
///
/// If an offset does not fit in an `i32`.
pub fn compute_icu_word_boundaries(
    breaks: &dyn TextBreaks,
    text: &[u16],
    starts: &mut Vec<i32>,
    ends: &mut Vec<i32>,
) {
    if text.is_empty() {
        return;
    }
    let Some(segments) = breaks.word_segments(text) else {
        return;
    };
    for segment in segments.iter().filter(|segment| segment.is_word) {
        starts.push(checked_cast_i32(segment.start));
        ends.push(checked_cast_i32(segment.end));
    }
}

/// Returns the start offsets of all sentences in `text`.
pub fn get_sentence_start_offsets(breaks: &dyn TextBreaks, text: &[u16]) -> Vec<i32> {
    sentence_segments(breaks, text)
        .iter()
        .map(|&(start, _)| checked_cast_i32(start))
        .collect()
}

/// Returns the end offsets of all sentences in `text`.
pub fn get_sentence_end_offsets(breaks: &dyn TextBreaks, text: &[u16]) -> Vec<i32> {
    sentence_segments(breaks, text)
        .iter()
        .map(|&(_, end)| checked_cast_i32(end))
        .collect()
}

/// The `(start, end)` of each sentence, from the sentence boundaries.
fn sentence_segments(breaks: &dyn TextBreaks, text: &[u16]) -> Vec<(usize, usize)> {
    match breaks.sentence_boundaries(text) {
        Some(boundaries) => boundaries
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .collect(),
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stands in for ICU in these tests. It is not ICU. It segments the way
    /// ICU does for the text that the tests use, with these rules:
    ///
    /// - A grapheme is a code point with the marks after it, a ZWJ with the code
    ///   point after it, a virama with a letter after it, and CR LF.
    /// - A word is a run of graphemes that start with a letter, a digit or `_`,
    ///   with an apostrophe between two of them. Runs of white space are one
    ///   segment. Every other grapheme is a segment of its own.
    /// - A sentence ends after a run of `.!?`, then spaces, unless a lower-case
    ///   letter follows. It also ends after each line break, and at the end of
    ///   the text.
    /// - A dictionary stands in for ICU's dictionary breaks. A run of Han
    ///   characters is one word, and the two Thai words of the test are
    ///   listed. Nothing else is in the dictionary.
    struct TestBreaks;

    /// The `(start, end)` of each dictionary word of `text`, in order.
    fn dictionary_words(text: &[u16]) -> Vec<(usize, usize)> {
        const THAI_WORDS: [&[u16]; 2] = [
            // "ภาษา" (language).
            &[0x0E20, 0x0E32, 0x0E29, 0x0E32],
            // "ไทย" (Thai).
            &[0x0E44, 0x0E17, 0x0E22],
        ];
        let is_han = |unit: u16| (0x4E00..=0x9FFF).contains(&unit);
        let mut words = Vec::new();
        let mut position = 0;
        while position < text.len() {
            if is_han(text[position]) {
                let mut end = position;
                while end < text.len() && is_han(text[end]) {
                    end += 1;
                }
                words.push((position, end));
                position = end;
            } else if let Some(word) = THAI_WORDS
                .iter()
                .find(|word| text[position..].starts_with(word))
            {
                words.push((position, position + word.len()));
                position += word.len();
            } else {
                position += 1;
            }
        }
        words
    }

    /// `(start, end, char)` of each code point, with `None` for a lone surrogate.
    fn code_points(text: &[u16]) -> Vec<(usize, usize, Option<char>)> {
        let mut out = Vec::new();
        let mut position = 0;
        for unit in char::decode_utf16(text.iter().copied()) {
            match unit {
                Ok(c) => {
                    let end = position + c.len_utf16();
                    out.push((position, end, Some(c)));
                    position = end;
                }
                Err(_) => {
                    out.push((position, position + 1, None));
                    position += 1;
                }
            }
        }
        out
    }

    fn is_mark(c: char) -> bool {
        matches!(
            u32::from(c),
            0x0300..=0x036F
                | 0x0483..=0x0489
                | 0x0591..=0x05BD
                | 0x0900..=0x0903
                | 0x093A..=0x094F
                | 0x0951..=0x0957
                | 0x0962..=0x0963
                | 0x0E31
                | 0x0E34..=0x0E3A
                | 0x0E47..=0x0E4E
                | 0x1AB0..=0x1AFF
                | 0x1DC0..=0x1DFF
                | 0x20D0..=0x20FF
                | 0xFE20..=0xFE2F
        )
    }

    /// Whether the code point at `next` is part of the grapheme that ends
    /// with `prev`.
    fn extends(prev: Option<char>, next: Option<char>) -> bool {
        let (Some(p), Some(n)) = (prev, next) else {
            return false;
        };
        is_mark(n) || n == '\u{200D}' || p == '\u{200D}' || (p == '\u{094D}' && n.is_alphabetic())
    }

    /// Grapheme clusters, as ranges of indices into `cps`.
    fn clusters(cps: &[(usize, usize, Option<char>)]) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut first = 0;
        while first < cps.len() {
            let mut end = first + 1;
            let crlf = cps[first].2 == Some('\r') && cps.get(end).and_then(|c| c.2) == Some('\n');
            if crlf {
                end += 1;
            } else {
                while end < cps.len() && extends(cps[end - 1].2, cps[end].2) {
                    end += 1;
                }
            }
            out.push((first, end));
            first = end;
        }
        out
    }

    fn is_word_base(c: Option<char>) -> bool {
        matches!(c, Some(ch) if ch == '_' || ch.is_alphanumeric())
    }

    fn word_segments(text: &[u16]) -> Vec<WordSegment> {
        let cps = code_points(text);
        let cl = clusters(&cps);
        let base = |k: usize| cps[cl[k].0].2;
        let dictionary = dictionary_words(text);
        let mut segments: Vec<WordSegment> = Vec::new();
        // The end of the dictionary word that is being passed over.
        let mut skip_until = 0;
        for k in 0..cl.len() {
            let start = cps[cl[k].0].0;
            if start < skip_until {
                continue;
            }
            if let Some(&(word_start, word_end)) = dictionary
                .iter()
                .find(|&&(word_start, _)| word_start == start)
            {
                segments.push(WordSegment {
                    start: word_start,
                    end: word_end,
                    is_word: true,
                });
                skip_until = word_end;
                continue;
            }
            let end = cps[cl[k].1 - 1].1;
            let previous_is_word = segments.last().is_some_and(|s| s.is_word && s.end == start);
            let next_is_word = k + 1 < cl.len() && is_word_base(base(k + 1));
            let is_word = is_word_base(base(k))
                || (base(k) == Some('\'') && previous_is_word && next_is_word);
            if is_word {
                match segments.last_mut() {
                    Some(last) if last.is_word && last.end == start => last.end = end,
                    _ => segments.push(WordSegment {
                        start,
                        end,
                        is_word: true,
                    }),
                }
                continue;
            }
            let is_space = matches!(base(k), Some(ch) if ch.is_whitespace());
            let last_is_space = segments.last().is_some_and(|last| {
                !last.is_word
                    && char::from_u32(u32::from(unit_at(text, last.start)))
                        .is_some_and(char::is_whitespace)
            });
            match segments.last_mut() {
                Some(last) if is_space && last_is_space && last.end == start => last.end = end,
                _ => segments.push(WordSegment {
                    start,
                    end,
                    is_word: false,
                }),
            }
        }
        segments
    }

    fn sentence_boundaries(text: &[u16]) -> Vec<usize> {
        if text.is_empty() {
            return Vec::new();
        }
        let cps = code_points(text);
        let n = cps.len();
        let length = text.len();
        let mut cuts = vec![0];
        let mut i = 0;
        while i < n {
            match cps[i].2 {
                Some('\n') | Some('\r') | Some('\u{2029}') => {
                    let mut j = i + 1;
                    if cps[i].2 == Some('\r') && cps.get(j).and_then(|c| c.2) == Some('\n') {
                        j += 1;
                    }
                    cuts.push(cps[j - 1].1);
                    i = j;
                }
                Some('.') | Some('!') | Some('?') => {
                    let mut j = i + 1;
                    while j < n && matches!(cps[j].2, Some('.' | '!' | '?')) {
                        j += 1;
                    }
                    let mut k = j;
                    while k < n && matches!(cps[k].2, Some(' ' | '\t')) {
                        k += 1;
                    }
                    if k < n {
                        match cps[k].2 {
                            // The line break itself cuts.
                            Some('\n' | '\r' | '\u{2029}') => {}
                            // No break before a lower-case letter.
                            Some(ch) if ch.is_lowercase() => {}
                            _ => cuts.push(cps[k].0),
                        }
                    }
                    i = j;
                }
                _ => i += 1,
            }
        }
        if cuts.last() != Some(&length) {
            cuts.push(length);
        }
        cuts
    }

    impl TextBreaks for TestBreaks {
        fn word_segments(&self, text: &[u16]) -> Option<Vec<WordSegment>> {
            Some(word_segments(text))
        }

        fn grapheme_boundaries(&self, text: &[u16]) -> Option<Vec<usize>> {
            if text.is_empty() {
                return Some(Vec::new());
            }
            let cps = code_points(text);
            let mut boundaries: Vec<usize> = clusters(&cps)
                .iter()
                .map(|&(first, _)| cps[first].0)
                .collect();
            boundaries.push(text.len());
            Some(boundaries)
        }

        fn sentence_boundaries(&self, text: &[u16]) -> Option<Vec<usize>> {
            Some(sentence_boundaries(text))
        }

        fn is_print(&self, c: u16) -> bool {
            char::from_u32(u32::from(c)).is_some_and(|ch| !ch.is_control())
        }

        fn is_punct(&self, c: u16) -> bool {
            c < 0x80 && b"!\"#%&'()*,-./:;?@[\\]_{}".contains(&(c as u8))
        }

        fn is_alnum(&self, c: u16) -> bool {
            char::from_u32(u32::from(c)).is_some_and(char::is_alphanumeric)
        }

        fn is_symbol(&self, c: u16) -> bool {
            if c < 0x80 {
                return b"$+<=>^`|~".contains(&(c as u8));
            }
            char::from_u32(u32::from(c))
                .is_some_and(|ch| !ch.is_alphanumeric() && !ch.is_whitespace() && !ch.is_control())
        }
    }

    fn text(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn find(
        text: &[u16],
        line_start_offsets: &[i32],
        boundary: TextBoundary,
        start_offset: usize,
        direction: MoveDirection,
    ) -> usize {
        find_accessible_text_boundary(
            &TestBreaks,
            text,
            line_start_offsets,
            boundary,
            start_offset,
            direction,
            TextAffinity::kDownstream,
        )
    }

    use MoveDirection::{kBackward, kForward};
    use TextBoundary::{kCharacter, kLineStart, kSentenceStart, kWordStart};

    #[test]
    fn find_accessible_text_boundary_word() {
        let text16 = text("Hello there.This/is\ntesting.");
        let text_length = text16.len();
        let line_start_offsets = [19];
        let f = |start, direction| find(&text16, &line_start_offsets, kWordStart, start, direction);
        assert_eq!(f(0, kForward), 6);
        assert_eq!(f(5, kBackward), 0);
        assert_eq!(f(6, kForward), 12);
        assert_eq!(f(11, kBackward), 6);
        assert_eq!(f(12, kBackward), 12);
        assert_eq!(f(15, kForward), 17);
        assert_eq!(f(15, kBackward), 12);
        assert_eq!(f(16, kForward), 17);
        assert_eq!(f(17, kForward), 20);
        assert_eq!(f(20, kForward), text_length);
        assert_eq!(f(text_length, kBackward), 20);
    }

    #[test]
    fn find_accessible_text_boundary_line() {
        let text16 = text("Line 1.\nLine 2\n\t");
        let text_length = text16.len();
        let line_start_offsets = [8, 15];
        let f = |start, direction| find(&text16, &line_start_offsets, kLineStart, start, direction);
        // Basic cases.
        assert_eq!(f(5, kForward), 8);
        assert_eq!(f(9, kBackward), 8);
        assert_eq!(f(10, kForward), 15);
        // Edge cases.
        assert_eq!(f(text_length, kBackward), 15);
        // At the start of the next line, searching backwards, it does not move.
        assert_eq!(f(15, kBackward), 15);
        // At a hard line break, searching backwards, it returns the start of the
        // previous line.
        assert_eq!(f(14, kBackward), 8);
        // At the start of a line, searching forwards, it returns the next line.
        assert_eq!(f(8, kForward), 15);
        // No previous line break, searching backwards, gives 0.
        assert_eq!(f(4, kBackward), 0);
        // At the start of the last line, searching forwards, gives the length.
        assert_eq!(f(15, kForward), text_length);
    }

    #[test]
    fn find_accessible_text_boundary_sentence() {
        let boundaries_at = |text16: &[u16], offset: usize| {
            let backwards = find(text16, &[], kSentenceStart, offset, kBackward);
            let forwards = find(text16, &[], kSentenceStart, offset, kForward);
            (backwards, forwards)
        };

        let text16 = text("Sentence 1. Sentence 2...\n\tSentence 3! Sentence 4");
        assert_eq!(boundaries_at(&text16, 5), (0, 12));
        // When a sentence ends with multiple punctuation, the first word
        // character that follows is the boundary.
        assert_eq!(boundaries_at(&text16, 16), (12, 27));
        // The same holds when the start is in the middle of that punctuation.
        assert_eq!(boundaries_at(&text16, 23), (12, 27));
        // In the whitespace between two sentences, the boundaries are those of
        // the previous sentence and the first non-whitespace of the next one.
        assert_eq!(boundaries_at(&text16, 38), (27, 39));
        // The end of the string ends the last sentence, with or without
        // punctuation.
        assert_eq!(boundaries_at(&text16, 44), (39, 49));

        // The sentence includes the whitespace up to the end of the string.
        let text2 = text("A sentence . \n\n\t\t\n");
        assert_eq!(boundaries_at(&text2, 10), (0, 18));
    }

    #[test]
    fn find_accessible_text_boundary_character() {
        let characters = [
            // An English word of four ASCII characters.
            "w",
            "o",
            "r",
            "d",
            " ",
            // A Hindi word (which means "Hindi") of three Devanagari characters.
            "\u{0939}\u{093F}",
            "\u{0928}\u{094D}",
            "\u{0926}\u{0940}",
            " ",
            // A Thai word (which means "feel") of three Thai characters.
            "\u{0E23}\u{0E39}\u{0E49}",
            "\u{0E2A}\u{0E36}",
            "\u{0E01}",
            " ",
        ];
        let mut text16: Vec<u16> = Vec::new();
        for character in characters {
            text16.extend(character.encode_utf16());
        }
        let verify = |offset: usize, start: usize, end: usize| {
            let backwards = find(&text16, &[], kCharacter, offset, kBackward);
            assert_eq!(backwards, start, "backwards at index {offset}");
            let forwards = find(&text16, &[], kCharacter, offset, kForward);
            assert_eq!(forwards, end, "forwards at index {offset}");
        };

        verify(0, 0, 1);
        verify(1, 1, 2);
        verify(2, 2, 3);
        verify(3, 3, 4);
        verify(4, 4, 5);
        verify(5, 5, 7);
        verify(6, 5, 7);
        verify(7, 7, 11);
        verify(8, 7, 11);
        verify(9, 7, 11);
        verify(10, 7, 11);
        verify(11, 11, 12);
        verify(12, 12, 15);
        verify(13, 12, 15);
        verify(14, 12, 15);
        verify(15, 15, 17);
        verify(16, 15, 17);
        verify(17, 17, 18);
        verify(18, 18, 19);
    }

    #[test]
    fn get_word_offsets_empty_test() {
        let text16 = text("");
        assert!(get_word_start_offsets(&TestBreaks, &text16).is_empty());
        assert!(get_word_end_offsets(&TestBreaks, &text16).is_empty());
    }

    #[test]
    fn blink_word_boundary_parity() {
        let text16: Vec<u16> = "\"This, \u{2600} \u{099C} is ... a---+++test. <p>word</p>\""
            .encode_utf16()
            .collect();
        let mut starts = Vec::new();
        let mut ends = Vec::new();
        compute_blink_compatible_word_boundaries(&TestBreaks, &text16, &mut starts, &mut ends);
        // Same golden as AXInlineTextBoxTest.GetWordBoundaries.
        assert_eq!(
            starts,
            [0, 1, 5, 7, 9, 11, 14, 18, 19, 25, 29, 31, 32, 33, 34, 38, 40, 41]
        );
        assert_eq!(
            ends,
            [1, 5, 6, 8, 10, 13, 17, 19, 25, 29, 30, 32, 33, 34, 38, 40, 41, 43]
        );
        let mut icu_starts = Vec::new();
        let mut icu_ends = Vec::new();
        compute_icu_word_boundaries(&TestBreaks, &text16, &mut icu_starts, &mut icu_ends);
        assert_ne!(starts, icu_starts);
        assert_ne!(ends, icu_ends);
    }

    #[test]
    fn blink_word_boundaries_use_utf16_and_dictionary_breaks() {
        let cases: [(&str, Vec<i32>, Vec<i32>); 8] = [
            ("\t \n\u{0B}\u{0C}\r", vec![], vec![]),
            ("\u{00a0}", vec![], vec![]),
            ("\u{3000}", vec![0], vec![1]),
            ("can't cafe\u{0301}", vec![0, 6], vec![5, 11]),
            (
                "a\u{1F469}\u{200d}\u{1F4BB} b",
                vec![0, 1, 7],
                vec![1, 6, 8],
            ),
            // Thai: "ภาษาไทย", two dictionary words.
            (
                "\u{0e20}\u{0e32}\u{0e29}\u{0e32}\u{0e44}\u{0e17}\u{0e22}",
                vec![0, 4],
                vec![4, 7],
            ),
            // Han: "中国", one word.
            ("\u{4e2d}\u{56fd}", vec![0], vec![2]),
            ("foo_bar", vec![0], vec![7]),
        ];
        for (text_str, expected_starts, expected_ends) in cases {
            let text16 = text(text_str);
            let mut starts = Vec::new();
            let mut ends = Vec::new();
            compute_blink_compatible_word_boundaries(&TestBreaks, &text16, &mut starts, &mut ends);
            assert_eq!(starts, expected_starts, "{text_str:?}");
            assert_eq!(ends, expected_ends, "{text_str:?}");
        }
    }

    #[test]
    fn get_word_start_offsets_basic_test() {
        let text16 = text("This is very simple input");
        assert_eq!(
            get_word_start_offsets(&TestBreaks, &text16),
            [0, 5, 8, 13, 20]
        );
    }

    #[test]
    fn get_word_end_offsets_basic_test() {
        let text16 = text("This is very simple input");
        assert_eq!(
            get_word_end_offsets(&TestBreaks, &text16),
            [4, 7, 12, 19, 25]
        );
    }

    #[test]
    fn get_word_start_offsets_malformed_input_test() {
        let text16 = text("..we *## should parse $#@$ through bad ,,  input");
        assert_eq!(
            get_word_start_offsets(&TestBreaks, &text16),
            [2, 9, 16, 27, 35, 43]
        );
    }

    #[test]
    fn get_sentence_start_offsets_basic_test() {
        let text16 = text("This is the first sentence. This is the second sentence");
        assert_eq!(get_sentence_start_offsets(&TestBreaks, &text16), [0, 28]);
    }

    #[test]
    fn get_sentence_end_offsets_basic_test() {
        let text16 = text("This is the first sentence. This is the second sentence");
        assert_eq!(get_sentence_end_offsets(&TestBreaks, &text16), [28, 55]);
    }

    #[test]
    fn get_sentence_start_offsets_malformed_input_test() {
        let text16 = text("is the first ... second.");
        assert_eq!(get_sentence_start_offsets(&TestBreaks, &text16), [0]);
    }

    #[test]
    fn get_sentence_end_offsets_malformed_input_test() {
        let text16 = text("is the first ... second.");
        assert_eq!(get_sentence_end_offsets(&TestBreaks, &text16), [24]);
    }
}
