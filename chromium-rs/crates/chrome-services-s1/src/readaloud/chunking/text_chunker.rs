// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/readaloud/chunking/text_chunker.{h,cc}`.
//!
//! The sentence boundaries come from ICU's sentence break iterator, which is
//! not ported. A caller passes it as a [`SentenceBreaker`].

use chromium_mojom::chrome::common::readaloud::read_aloud::Speaker;

/// Target chunk size in 16-bit code units for prosody grouping.
const TARGET_CHUNK_SIZE: usize = 450;

/// Strategy used when segmenting text into chunks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkingMode {
    /// Fast sentence-based chunking using ICU sentence break iteration.
    Speed,
    /// High-quality chunking optimized for natural prosody and paragraph
    /// grouping.
    Quality,
}

/// A contiguous segment of text within the original string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextChunk<'a> {
    /// A zero-copy view of a slice of the original text.
    pub text: &'a [u16],
    /// The 0-based code unit offset of this chunk relative to the original text
    /// with whitespace trimmed. Measured in UTF-16 code units, not code points.
    pub start_code_unit_offset: usize,
    pub speaker: Speaker,
}

/// The sentence break iterator (`base::i18n::BreakIterator` in
/// `BREAK_SENTENCE` mode). It is not ported.
pub trait SentenceBreaker {
    /// The end positions of the sentences of `text`, in increasing order, the
    /// last one being `text.len()`. The first sentence starts at 0. `locale_tag`
    /// is a BCP-47 tag, or `None` for the system ICU locale. Returns `None` if
    /// the iterator cannot be initialised.
    fn sentence_ends(&self, text: &[u16], locale_tag: Option<&str>) -> Option<Vec<usize>>;
}

/// `base::IsUnicodeWhitespace` as used by `TrimWhitespace(..., TRIM_ALL)`:
/// the characters of `WHITESPACE_UNICODE` in `base/strings/whitespace_constants.h`.
fn is_unicode_whitespace(c: u16) -> bool {
    matches!(
        c,
        0x09..=0x0D
            | 0x20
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

fn is_newline(c: &u16) -> bool {
    // u"\n\r"
    *c == 0x0A || *c == 0x0D
}

/// Returns `(start, end)` of `text` without leading and trailing whitespace.
/// For text that is all whitespace, `start == end`.
fn trimmed_bounds(text: &[u16]) -> (usize, usize) {
    let start = text
        .iter()
        .position(|&c| !is_unicode_whitespace(c))
        .unwrap_or(text.len());
    let end = text
        .iter()
        .rposition(|&c| !is_unicode_whitespace(c))
        .map_or(start, |last| last + 1);
    (start, end)
}

/// Returns the sentence end positions for `text`, or `None` when the iterator
/// does not exist. Empty text has no iterator.
fn sentence_ends<B: SentenceBreaker + ?Sized>(
    breaker: &B,
    text: &[u16],
    locale_tag: Option<&str>,
) -> Option<Vec<usize>> {
    if text.is_empty() {
        return None;
    }
    breaker.sentence_ends(text, locale_tag)
}

/// Trims the sentence boundary range `[start, end)` and, if non-empty, appends
/// it to `chunks`. The first chunk starts at 0; each later chunk follows the
/// previous one plus exactly one separator code unit.
fn process_next_sentence<'a>(
    text: &'a [u16],
    start: usize,
    end: usize,
    chunks: &mut Vec<TextChunk<'a>>,
) {
    let Some(sentence) = text.get(start..end) else {
        return;
    };
    let (trim_start, trim_end) = trimmed_bounds(sentence);
    if trim_start == trim_end {
        return;
    }
    let trimmed = sentence.get(trim_start..trim_end).unwrap_or(&[]);
    let offset = match chunks.last() {
        None => 0,
        Some(last) => last
            .start_code_unit_offset
            .saturating_add(last.text.len())
            .saturating_add(1),
    };
    chunks.push(TextChunk {
        text: trimmed,
        start_code_unit_offset: offset,
        speaker: Speaker::default(),
    });
}

/// Returns the whitespace before and after `trimmed` within `sentence`.
fn get_surrounding_whitespace(sentence: &[u16]) -> (&[u16], &[u16]) {
    let (start, end) = trimmed_bounds(sentence);
    (
        sentence.get(..start).unwrap_or(&[]),
        sentence.get(end..).unwrap_or(&[]),
    )
}

/// Whether the accumulated chunk must be flushed before the next sentence: it
/// has a paragraph break in its leading whitespace, or it would become longer
/// than `max_chunk_size`.
fn should_flush_before_sentence(
    accum_start: Option<usize>,
    sentence_end: usize,
    leading_ws: &[u16],
    max_chunk_size: usize,
) -> bool {
    let Some(accum_start) = accum_start else {
        return false;
    };
    leading_ws.iter().any(is_newline) || sentence_end.saturating_sub(accum_start) > max_chunk_size
}

fn chunk_text_speed_mode<'a>(text: &'a [u16], sentence_ends: &[usize]) -> Vec<TextChunk<'a>> {
    let mut chunks = Vec::new();
    let mut prev = 0;
    for &end in sentence_ends {
        process_next_sentence(text, prev, end, &mut chunks);
        prev = end;
    }
    chunks
}

fn chunk_text_quality_mode<'a>(text: &'a [u16], sentence_ends: &[usize]) -> Vec<TextChunk<'a>> {
    let mut chunks = Vec::new();
    // The accumulated range `[start, end)`, if any.
    let mut accum: Option<(usize, usize)> = None;
    let mut prev = 0;
    for &sentence_end in sentence_ends {
        let sentence_start = prev;
        prev = sentence_end;
        let Some(sentence) = text.get(sentence_start..sentence_end) else {
            continue;
        };
        let (trim_start, trim_end) = trimmed_bounds(sentence);
        if trim_start == trim_end {
            // A whitespace-only segment with a newline or paragraph break
            // flushes the accumulated chunk before it is skipped.
            if sentence.iter().any(is_newline) {
                flush_accumulator(&mut accum, text, &mut chunks);
            }
            continue;
        }
        let (leading_ws, trailing_ws) = get_surrounding_whitespace(sentence);
        // Flush before appending if there is a paragraph boundary in the leading
        // whitespace, or if adding this sentence exceeds the target size.
        if should_flush_before_sentence(
            accum.map(|(start, _)| start),
            sentence_end,
            leading_ws,
            TARGET_CHUNK_SIZE,
        ) {
            flush_accumulator(&mut accum, text, &mut chunks);
        }
        let start = accum.map_or(sentence_start, |(start, _)| start);
        accum = Some((start, sentence_end));
        // Flush after appending if there is a paragraph boundary in the trailing
        // whitespace.
        if trailing_ws.iter().any(is_newline) {
            flush_accumulator(&mut accum, text, &mut chunks);
        }
    }
    flush_accumulator(&mut accum, text, &mut chunks);
    chunks
}

fn flush_accumulator<'a>(
    accum: &mut Option<(usize, usize)>,
    text: &'a [u16],
    chunks: &mut Vec<TextChunk<'a>>,
) {
    if let Some((start, end)) = accum.take() {
        process_next_sentence(text, start, end, chunks);
    }
}

/// Splits `text` into sentence chunks according to `mode`. Leading and trailing
/// whitespace is trimmed from each chunk. `locale_tag` is the optional BCP-47
/// tag for sentence breaking. Returns no chunks if `text` is empty or contains
/// only whitespace.
pub fn chunk_text<'a, B: SentenceBreaker + ?Sized>(
    text: &'a [u16],
    mode: ChunkingMode,
    locale_tag: Option<&str>,
    breaker: &B,
) -> Vec<TextChunk<'a>> {
    let Some(ends) = sentence_ends(breaker, text, locale_tag) else {
        return Vec::new();
    };
    match mode {
        ChunkingMode::Speed => chunk_text_speed_mode(text, &ends),
        ChunkingMode::Quality => chunk_text_quality_mode(text, &ends),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives the sentence ends that ICU's sentence break iterator gives for the
    /// input of each test. ICU is not ported.
    struct FixedBreaks(Vec<usize>);

    impl SentenceBreaker for FixedBreaks {
        fn sentence_ends(&self, _text: &[u16], _locale_tag: Option<&str>) -> Option<Vec<usize>> {
            Some(self.0.clone())
        }
    }

    fn u16s(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn texts<'a>(chunks: &[TextChunk<'a>]) -> Vec<Vec<u16>> {
        chunks.iter().map(|c| c.text.to_vec()).collect()
    }

    fn offsets(chunks: &[TextChunk<'_>]) -> Vec<usize> {
        chunks.iter().map(|c| c.start_code_unit_offset).collect()
    }

    fn speed<'a>(text: &'a [u16], breaks: Vec<usize>, locale: Option<&str>) -> Vec<TextChunk<'a>> {
        chunk_text(text, ChunkingMode::Speed, locale, &FixedBreaks(breaks))
    }

    fn quality<'a>(text: &'a [u16], breaks: Vec<usize>) -> Vec<TextChunk<'a>> {
        chunk_text(
            text,
            ChunkingMode::Quality,
            Some("en-US"),
            &FixedBreaks(breaks),
        )
    }

    #[test]
    fn empty_text_returns_empty_chunks() {
        assert!(speed(&[], vec![], None).is_empty());
    }

    #[test]
    fn single_sentence_speed_mode() {
        let text = u16s("Hello world, this is a single sentence.");
        let chunks = speed(&text, vec![text.len()], None);
        assert_eq!(texts(&chunks), vec![text.clone()]);
        assert_eq!(offsets(&chunks), vec![0]);
    }

    #[test]
    fn multi_sentence_speed_mode() {
        let text = u16s("First sentence. Second sentence! Third sentence?");
        let chunks = speed(&text, vec![16, 33, 48], None);
        assert_eq!(
            texts(&chunks),
            vec![
                u16s("First sentence."),
                u16s("Second sentence!"),
                u16s("Third sentence?"),
            ]
        );
        assert_eq!(offsets(&chunks), vec![0, 16, 33]);
    }

    #[test]
    fn sentences_with_whitespace_speed_mode() {
        let text = u16s("   Hello   .   World   ");
        let chunks = speed(&text, vec![15, 23], None);
        assert_eq!(texts(&chunks), vec![u16s("Hello   ."), u16s("World")]);
        // Leading whitespace is not counted.
        assert_eq!(offsets(&chunks), vec![0, 10]);
    }

    #[test]
    fn multi_byte_characters_speed_mode() {
        let text = u16s("こんにちは。元気ですか？ はい。");
        let chunks = speed(&text, vec![6, 13, 16], Some("ja-JP"));
        assert_eq!(
            texts(&chunks),
            vec![u16s("こんにちは。"), u16s("元気ですか？"), u16s("はい。")]
        );
        // A separator is counted even though the source has no space here.
        assert_eq!(offsets(&chunks), vec![0, 7, 14]);
    }

    #[test]
    fn abbreviations_speed_mode() {
        let text = u16s("Mr. Smith went home. He was tired.");
        let chunks = speed(&text, vec![4, 21, 34], Some("en-US"));
        assert_eq!(
            texts(&chunks),
            vec![u16s("Mr."), u16s("Smith went home."), u16s("He was tired.")]
        );
        assert_eq!(offsets(&chunks), vec![0, 4, 21]);
    }

    #[test]
    fn whitespace_only_returns_empty() {
        let text = u16s("   ");
        assert!(speed(&text, vec![3], None).is_empty());
    }

    #[test]
    fn default_locale_none_speed_mode() {
        let text = u16s("First sentence. Second sentence.");
        let chunks = chunk_text(&text, ChunkingMode::Speed, None, &FixedBreaks(vec![16, 32]));
        assert_eq!(
            texts(&chunks),
            vec![u16s("First sentence."), u16s("Second sentence.")]
        );
    }

    #[test]
    fn custom_locale_explicit_tag_speed_mode() {
        let text = u16s("こんにちは。元気ですか？");
        let chunks = speed(&text, vec![6, 12], Some("ja-JP"));
        assert_eq!(
            texts(&chunks),
            vec![u16s("こんにちは。"), u16s("元気ですか？")]
        );
    }

    #[test]
    fn quality_empty_string_returns_empty() {
        assert!(quality(&[], vec![]).is_empty());
    }

    #[test]
    fn quality_whitespace_only_returns_empty() {
        let text = u16s("   \n\t  ");
        assert!(quality(&text, vec![4, 7]).is_empty());
    }

    #[test]
    fn quality_small_sentences_grouped() {
        let text = u16s("First sentence. Second sentence! Third sentence?");
        let chunks = quality(&text, vec![16, 33, 48]);
        assert_eq!(texts(&chunks), vec![text.clone()]);
        assert_eq!(offsets(&chunks), vec![0]);
    }

    #[test]
    fn quality_paragraph_boundary_respect() {
        let text = u16s("First paragraph sentence.\nSecond paragraph sentence.");
        let chunks = quality(&text, vec![26, 52]);
        assert_eq!(
            texts(&chunks),
            vec![
                u16s("First paragraph sentence."),
                u16s("Second paragraph sentence."),
            ]
        );
        assert_eq!(offsets(&chunks), vec![0, 26]);
    }

    #[test]
    fn quality_single_sentence_exceeds_threshold() {
        let mut long_sentence = vec![u16::from(b'A'); 500];
        long_sentence.push(u16::from(b'.'));
        let mut text = long_sentence.clone();
        text.extend(u16s(" Short sentence."));
        let chunks = quality(&text, vec![502, 517]);
        assert_eq!(texts(&chunks), vec![long_sentence, u16s("Short sentence.")]);
        assert_eq!(offsets(&chunks), vec![0, 502]);
    }

    #[test]
    fn quality_leading_and_trailing_newlines() {
        let text = u16s("\n\n  First paragraph.  \n\n  Second paragraph.  \n\n");
        let chunks = quality(&text, vec![2, 24, 47]);
        assert_eq!(
            texts(&chunks),
            vec![u16s("First paragraph."), u16s("Second paragraph.")]
        );
        assert_eq!(offsets(&chunks), vec![0, 17]);
    }

    #[test]
    fn quality_unicode_and_surrogate_pairs() {
        let text =
            u16s("Hello \u{10431} world. Next \u{10431} sentence.\nNew \u{10431} paragraph.");
        let chunks = quality(&text, vec![16, 34, 51]);
        assert_eq!(
            texts(&chunks),
            vec![
                u16s("Hello \u{10431} world. Next \u{10431} sentence."),
                u16s("New \u{10431} paragraph."),
            ]
        );
        assert_eq!(offsets(&chunks), vec![0, 34]);
    }

    #[test]
    fn quality_windows_crlf_paragraph_boundary() {
        let text = u16s("First paragraph sentence.\r\nSecond paragraph sentence.");
        let chunks = quality(&text, vec![27, 53]);
        assert_eq!(
            texts(&chunks),
            vec![
                u16s("First paragraph sentence."),
                u16s("Second paragraph sentence."),
            ]
        );
        // "\r\n" collapses to a single separator.
        assert_eq!(offsets(&chunks), vec![0, 26]);
    }

    #[test]
    fn quality_multiple_sentences_accumulate_exceeding_threshold() {
        let mut s1 = vec![u16::from(b'A'); 249];
        s1.push(u16::from(b'.'));
        let mut s2 = vec![u16::from(b'B'); 249];
        s2.push(u16::from(b'.'));
        let mut text = s1.clone();
        text.push(u16::from(b' '));
        text.extend(s2.iter().copied());
        let chunks = quality(&text, vec![251, 501]);
        assert_eq!(texts(&chunks), vec![s1, s2]);
        assert_eq!(offsets(&chunks), vec![0, 251]);
    }

    #[test]
    fn trimmed_bounds_ideographic_space() {
        assert_eq!(trimmed_bounds(&u16s("  \u{3000}x \t")), (3, 4));
        assert_eq!(trimmed_bounds(&u16s("   ")), (3, 3));
    }
}
