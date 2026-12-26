// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/readaloud/timeline/playback_timeline.{h,cc}`.
//!
//! The sentence and word boundaries come from ICU in C++. Here a caller
//! supplies them with a [`TextBreaker`], and the timeline is built with
//! [`PlaybackTimeline::new`].
//!
//! The C++ chunks are views into one document buffer. Here each chunk owns its
//! UTF-16 text, so [`PlaybackTimeline::chunks`] builds the views on each call.

use chrome_installer_s1::chrome::services::readaloud::word_timing::WordTiming;
use chrome_services_s1::readaloud::chunking::text_chunker::{
    chunk_text, ChunkingMode, SentenceBreaker, TextChunk,
};
use chrome_services_s1::readaloud::timeline::timeline_position::TimelinePosition;
use chromium_base::time::TimeDelta;
use chromium_mojom::chrome::common::readaloud::read_aloud::{Speaker, TextSegment};

/// `PlaybackTimeline::kEstimatedDurationPerChar`: the estimated speaking time of
/// one 16-bit code unit at 1.0x speed, before the synthesis timings arrive.
pub const ESTIMATED_DURATION_PER_CHAR: TimeDelta = TimeDelta::from_millis(65);

/// One segment of a word break iterator's output, as `base::i18n::BreakIterator`
/// in `BREAK_WORD` mode gives it: the range between two boundaries, and whether
/// it is a word (`IsWord()`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WordSegment {
    /// `prev()`: the start of the segment, in code units.
    pub start: usize,
    /// `pos()`: the end of the segment, in code units.
    pub end: usize,
    /// `IsWord()`.
    pub is_word: bool,
}

/// The word break iterator. ICU is not ported.
pub trait WordBreaker {
    /// The segments of `text` in order, which together cover it. `None` if the
    /// iterator cannot be initialised.
    fn word_segments(&self, text: &[u16]) -> Option<Vec<WordSegment>>;
}

/// The sentence and word break iterators that the timeline uses.
pub trait TextBreaker: SentenceBreaker + WordBreaker {}

impl<T: SentenceBreaker + WordBreaker + ?Sized> TextBreaker for T {}

/// A chunk that the timeline stores. `text` is the chunk's own copy.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StoredChunk {
    text: Vec<u16>,
    start_code_unit_offset: usize,
    speaker: Speaker,
}

/// `readaloud::PlaybackTimeline`.
pub struct PlaybackTimeline {
    /// The break iterators, used by `SetTextContent` and the snapping.
    breaker: Box<dyn TextBreaker>,
    /// `is_initialized_`.
    is_initialized: bool,
    /// `chunks_`.
    chunks: Vec<StoredChunk>,
    /// `static_est_start_times_1_0x_`.
    static_est_start_times_1_0x: Vec<TimeDelta>,
    /// `deviations_1_0x_`.
    deviations_1_0x: Vec<TimeDelta>,
    /// `sentence_word_timings_`.
    sentence_word_timings: Vec<Vec<WordTiming>>,
}

/// `kEstimatedDurationPerChar * count`, with the C++ saturating multiplication.
fn estimated_duration(count: usize) -> TimeDelta {
    ESTIMATED_DURATION_PER_CHAR.mul(i64::try_from(count).unwrap_or(i64::MAX))
}

/// `delta < TimeDelta()`.
fn is_negative(delta: TimeDelta) -> bool {
    delta.in_micros() < 0
}

/// Snaps `target_offset` within `text` to the start of the word that covers it,
/// so that seeking never splits a word.
fn snap_to_word_start(breaker: &dyn WordBreaker, text: &[u16], target_offset: usize) -> usize {
    if target_offset == 0 || text.is_empty() {
        return 0;
    }
    if target_offset >= text.len() {
        return text.len();
    }
    let Some(segments) = breaker.word_segments(text) else {
        return target_offset;
    };
    let mut last_word_start = 0;
    for segment in segments {
        if !segment.is_word {
            continue;
        }
        let word_start = segment.start;
        let word_end = segment.end;
        if target_offset >= word_start && target_offset < word_end {
            return word_start;
        }
        if word_start <= target_offset {
            last_word_start = word_start;
        } else {
            break;
        }
    }
    last_word_start
}

impl PlaybackTimeline {
    /// `PlaybackTimeline()`, with the break iterators it uses.
    pub fn new(breaker: Box<dyn TextBreaker>) -> Self {
        Self {
            breaker,
            is_initialized: false,
            chunks: Vec::new(),
            static_est_start_times_1_0x: Vec::new(),
            deviations_1_0x: Vec::new(),
            sentence_word_timings: Vec::new(),
        }
    }

    /// `SetTextContent(segments, locale_tag)`. Stores the segments in one
    /// document and splits each into sentence chunks. `None` entries are
    /// skipped, as null pointers are in C++. `locale_tag` is a BCP-47 tag, or
    /// `None`.
    ///
    /// Must be called after [`clear`](Self::clear) if the timeline has chunks.
    pub fn set_text_content(&mut self, segments: &[Option<TextSegment>], locale_tag: Option<&str>) {
        debug_assert!(
            !self.is_initialized,
            "Mid-session re-chunking is prohibited; call Clear() before SetTextContent()."
        );
        self.clear();
        let mut document_offset = 0usize;
        for segment in segments.iter().flatten() {
            if segment.text.is_empty() {
                continue;
            }
            let segment_text: Vec<u16> = segment.text.encode_utf16().collect();
            // Always use ChunkingMode::Speed, so the chunks are the atomic
            // sentences rather than prosody groups.
            let sentence_chunks = chunk_text(
                &segment_text,
                ChunkingMode::Speed,
                locale_tag,
                self.breaker.as_ref(),
            );
            // The chunker counts from 0 within the segment. Shift the chunks so the
            // document's offsets continue across segments, with one separator after
            // the previous segment's last chunk.
            let shifted: Vec<StoredChunk> = sentence_chunks
                .iter()
                .map(|chunk| StoredChunk {
                    text: chunk.text.to_vec(),
                    start_code_unit_offset: chunk.start_code_unit_offset + document_offset,
                    speaker: segment.speaker,
                })
                .collect();
            if let Some(last) = shifted.last() {
                document_offset = last.start_code_unit_offset + last.text.len() + 1;
            }
            self.chunks.extend(shifted);
        }
        let mut cumulative_est_time = TimeDelta::ZERO;
        self.static_est_start_times_1_0x.reserve(self.chunks.len());
        for chunk in &self.chunks {
            self.static_est_start_times_1_0x.push(cumulative_est_time);
            cumulative_est_time += estimated_duration(chunk.text.len());
        }
        self.deviations_1_0x = vec![TimeDelta::ZERO; self.chunks.len()];
        self.sentence_word_timings = vec![Vec::new(); self.chunks.len()];
        if !self.chunks.is_empty() {
            self.is_initialized = true;
        }
    }

    /// `Clear()`: resets all the timeline data.
    pub fn clear(&mut self) {
        self.chunks.clear();
        self.static_est_start_times_1_0x.clear();
        self.deviations_1_0x.clear();
        self.sentence_word_timings.clear();
        self.is_initialized = false;
    }

    /// `GetChunkCount()`.
    pub fn get_chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// `chunks()`: the chunks, with their text as views into this timeline.
    pub fn chunks(&self) -> Vec<TextChunk<'_>> {
        self.chunks.iter().map(|chunk| Self::view(chunk)).collect()
    }

    /// The view of a stored chunk.
    fn view(chunk: &StoredChunk) -> TextChunk<'_> {
        TextChunk {
            text: &chunk.text,
            start_code_unit_offset: chunk.start_code_unit_offset,
            speaker: chunk.speaker,
        }
    }

    /// `ResolveSegmentOffset(segment_index, character_offset)`. Returns `None` if
    /// `segment_index` is out of bounds or `character_offset` is past the end of
    /// the chunk.
    pub fn resolve_segment_offset(
        &self,
        segment_index: u32,
        character_offset: u32,
    ) -> Option<TimelinePosition> {
        let index = usize::try_from(segment_index).ok()?;
        let chunk = self.chunks.get(index)?;
        if usize::try_from(character_offset).ok()? > chunk.text.len() {
            return None;
        }
        let mut chunk_start_time = *self.static_est_start_times_1_0x.get(index)?;
        for deviation in self.deviations_1_0x.iter().take(index) {
            chunk_start_time += *deviation;
        }
        let chunk_duration = self.get_chunk_duration(index);
        let offset_in_chunk =
            self.resolve_time_in_chunk_for_char_offset(index, character_offset, chunk_duration);
        let chunk_end_time = chunk_start_time + chunk_duration;
        Some(TimelinePosition::new(
            segment_index,
            &Self::view(chunk),
            character_offset,
            chunk_start_time + offset_in_chunk,
            chunk_end_time,
        ))
    }

    /// `ResolveTimeOffset(target_time_1_0x)`. Returns `None` if the timeline is
    /// empty, or if the target is negative or `TimeDelta::Max()`.
    pub fn resolve_time_offset(&self, target_time_1_0x: TimeDelta) -> Option<TimelinePosition> {
        if self.chunks.is_empty()
            || is_negative(target_time_1_0x)
            || target_time_1_0x == TimeDelta::MAX
        {
            return None;
        }
        let mut cumulative_deviation = TimeDelta::ZERO;
        for (index, (&est_start, &deviation)) in self
            .static_est_start_times_1_0x
            .iter()
            .zip(self.deviations_1_0x.iter())
            .enumerate()
        {
            let chunk_start = est_start + cumulative_deviation;
            let chunk_duration = self.get_chunk_duration(index);
            let chunk_end = chunk_start + chunk_duration;
            cumulative_deviation += deviation;
            if target_time_1_0x < chunk_end {
                let chunk = self.chunks.get(index)?;
                let offset_in_chunk = target_time_1_0x - chunk_start;
                let char_offset_in_chunk =
                    self.resolve_char_offset_in_chunk(index, offset_in_chunk, chunk_duration);
                return Some(TimelinePosition::new(
                    u32::try_from(index).unwrap_or(u32::MAX),
                    &Self::view(chunk),
                    char_offset_in_chunk,
                    target_time_1_0x,
                    chunk_end,
                ));
            }
        }
        // The target is at or past the end of the timeline: clamp to the end of
        // the final chunk.
        let last_index = self.chunks.len().checked_sub(1)?;
        let last = self.chunks.get(last_index)?;
        let total_duration = self.get_total_duration();
        Some(TimelinePosition::new(
            u32::try_from(last_index).unwrap_or(u32::MAX),
            &Self::view(last),
            u32::try_from(last.text.len()).unwrap_or(u32::MAX),
            target_time_1_0x.min(total_duration),
            total_duration,
        ))
    }

    /// `UpdateSentenceDuration(sentence_index, actual_duration, word_timings)`.
    /// Records the actual duration of a chunk, as its deviation from the
    /// character estimate, and its word timings if any are given. An index out
    /// of bounds does nothing.
    pub fn update_sentence_duration(
        &mut self,
        sentence_index: u32,
        actual_duration: TimeDelta,
        word_timings: Vec<WordTiming>,
    ) {
        let Ok(index) = usize::try_from(sentence_index) else {
            return;
        };
        let Some(chunk) = self.chunks.get(index) else {
            return;
        };
        let est_duration = estimated_duration(chunk.text.len());
        if let Some(deviation) = self.deviations_1_0x.get_mut(index) {
            *deviation = actual_duration - est_duration;
        }
        if !word_timings.is_empty() {
            if let Some(timings) = self.sentence_word_timings.get_mut(index) {
                *timings = word_timings;
            }
        }
    }

    /// `GetTotalDuration()`: the estimated 1.0x duration of the document, with
    /// the deviations recorded so far. Zero if the timeline is empty.
    pub fn get_total_duration(&self) -> TimeDelta {
        let Some(last) = self.chunks.last() else {
            return TimeDelta::ZERO;
        };
        let last_start = self
            .static_est_start_times_1_0x
            .last()
            .copied()
            .unwrap_or(TimeDelta::ZERO);
        let mut total = last_start + estimated_duration(last.text.len());
        for deviation in &self.deviations_1_0x {
            total += *deviation;
        }
        total
    }

    /// `GetChunkDuration(chunk_index)`: the estimate of the chunk, with its
    /// deviation. Zero for an index out of bounds.
    fn get_chunk_duration(&self, chunk_index: usize) -> TimeDelta {
        let Some(chunk) = self.chunks.get(chunk_index) else {
            return TimeDelta::ZERO;
        };
        let deviation = self
            .deviations_1_0x
            .get(chunk_index)
            .copied()
            .unwrap_or(TimeDelta::ZERO);
        estimated_duration(chunk.text.len()) + deviation
    }

    /// `ResolveCharOffsetInChunk`: the character offset in the chunk that is
    /// playing at `offset_in_chunk`, snapped to the start of its word.
    fn resolve_char_offset_in_chunk(
        &self,
        chunk_index: usize,
        offset_in_chunk: TimeDelta,
        chunk_duration: TimeDelta,
    ) -> u32 {
        let Some(chunk) = self.chunks.get(chunk_index) else {
            return 0;
        };
        if offset_in_chunk <= TimeDelta::ZERO || chunk_duration <= TimeDelta::ZERO {
            return 0;
        }
        // 1. If synthesized word timings exist, use them and snap to the start of
        // the word.
        let timings = self
            .sentence_word_timings
            .get(chunk_index)
            .map_or(&[][..], Vec::as_slice);
        if !timings.is_empty() {
            let mut last_word_offset: usize = 0;
            for word in timings {
                let word_start = word.start_character_offset as usize;
                let rel_start = if word_start >= chunk.start_code_unit_offset {
                    word_start - chunk.start_code_unit_offset
                } else {
                    word_start
                };
                let rel_start = rel_start.min(chunk.text.len());
                if offset_in_chunk >= word.start_time && offset_in_chunk < word.end_time {
                    return u32::try_from(rel_start).unwrap_or(u32::MAX);
                }
                if word.start_time <= offset_in_chunk {
                    last_word_offset = rel_start;
                } else {
                    break;
                }
            }
            return u32::try_from(last_word_offset).unwrap_or(u32::MAX);
        }
        // 2. Otherwise estimate the character index linearly, and snap it back to
        // the start of its word.
        let ratio = offset_in_chunk.in_secs_f64() / chunk_duration.in_secs_f64();
        let raw_char_offset = ((ratio * chunk.text.len() as f64) as usize).min(chunk.text.len());
        u32::try_from(snap_to_word_start(
            self.breaker.as_ref(),
            &chunk.text,
            raw_char_offset,
        ))
        .unwrap_or(u32::MAX)
    }

    /// `ResolveTimeInChunkForCharOffset`: the time in the chunk at which
    /// `char_offset_in_chunk` starts.
    fn resolve_time_in_chunk_for_char_offset(
        &self,
        chunk_index: usize,
        char_offset_in_chunk: u32,
        chunk_duration: TimeDelta,
    ) -> TimeDelta {
        let Some(chunk) = self.chunks.get(chunk_index) else {
            return TimeDelta::ZERO;
        };
        if char_offset_in_chunk == 0 || chunk.text.is_empty() || chunk_duration <= TimeDelta::ZERO {
            return TimeDelta::ZERO;
        }
        let char_offset = usize::try_from(char_offset_in_chunk).unwrap_or(usize::MAX);
        if char_offset >= chunk.text.len() {
            return chunk_duration;
        }
        // 1. With synthesized word timings, the sequencer drops the words that end
        // before the offset. Return the start of the first word it keeps, so that
        // the time matches the audio that plays.
        let timings = self
            .sentence_word_timings
            .get(chunk_index)
            .map_or(&[][..], Vec::as_slice);
        if !timings.is_empty() {
            let min_global_offset = chunk.start_code_unit_offset + char_offset;
            for word in timings {
                let word_end = word.end_character_offset as usize;
                let word_start = word.start_character_offset as usize;
                if word_end <= min_global_offset && word_start < min_global_offset {
                    continue;
                }
                return word.start_time.max(TimeDelta::ZERO).min(chunk_duration);
            }
            return chunk_duration;
        }
        // 2. Otherwise interpolate across the chunk's duration.
        let scaled = chunk_duration.mul(i64::from(char_offset_in_chunk));
        let len = i64::try_from(chunk.text.len()).unwrap_or(i64::MAX);
        TimeDelta::from_micros(scaled.in_micros() / len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sentence and word boundaries that stand in for ICU, for the inputs of the
    /// tests. A sentence ends after `.`, `!` or `?` and the spaces that follow.
    /// A word is a run of letters and digits. Other runs are not words.
    struct RuleBreaker;

    fn is_word_char(c: u16) -> bool {
        char::from_u32(u32::from(c)).is_some_and(char::is_alphanumeric)
    }

    impl SentenceBreaker for RuleBreaker {
        fn sentence_ends(&self, text: &[u16], _locale_tag: Option<&str>) -> Option<Vec<usize>> {
            let mut ends = Vec::new();
            let mut i = 0;
            while i < text.len() {
                let c = text[i];
                i += 1;
                if matches!(c, 0x2E | 0x21 | 0x3F) {
                    let mut end = i;
                    while end < text.len() && matches!(text[end], 0x20 | 0x09 | 0x0A | 0x0D) {
                        end += 1;
                    }
                    if end == text.len() || end > i {
                        ends.push(end);
                        i = end;
                    }
                }
            }
            if ends.last() != Some(&text.len()) && !text.is_empty() {
                ends.push(text.len());
            }
            Some(ends)
        }
    }

    impl WordBreaker for RuleBreaker {
        fn word_segments(&self, text: &[u16]) -> Option<Vec<WordSegment>> {
            let mut segments = Vec::new();
            let mut start = 0;
            while start < text.len() {
                let word = text.get(start).is_some_and(|&c| is_word_char(c));
                let mut end = start + 1;
                if word {
                    while text.get(end).is_some_and(|&c| is_word_char(c)) {
                        end += 1;
                    }
                } else if text
                    .get(start)
                    .is_some_and(|&c| matches!(c, 0x20 | 0x09 | 0x0A | 0x0D))
                {
                    while text
                        .get(end)
                        .is_some_and(|&c| matches!(c, 0x20 | 0x09 | 0x0A | 0x0D))
                    {
                        end += 1;
                    }
                }
                segments.push(WordSegment {
                    start,
                    end,
                    is_word: word,
                });
                start = end;
            }
            Some(segments)
        }
    }

    fn timeline() -> PlaybackTimeline {
        PlaybackTimeline::new(Box::new(RuleBreaker))
    }

    fn seg(index: u32, text: &str, speaker: Speaker) -> Option<TextSegment> {
        Some(TextSegment {
            segment_index: index,
            text: text.to_string(),
            speaker,
        })
    }

    fn ms(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    /// `n * kEstimatedDurationPerChar`.
    fn per(n: i64) -> TimeDelta {
        ESTIMATED_DURATION_PER_CHAR.mul(n)
    }

    /// The text and start offset of each chunk.
    fn summary(t: &PlaybackTimeline) -> Vec<(String, usize)> {
        t.chunks()
            .iter()
            .map(|c| (String::from_utf16_lossy(c.text), c.start_code_unit_offset))
            .collect()
    }

    fn pairs(list: &[(&str, usize)]) -> Vec<(String, usize)> {
        list.iter().map(|(s, o)| (s.to_string(), *o)).collect()
    }

    fn word(start_ms: i64, end_ms: i64, start: u32, end: u32) -> WordTiming {
        WordTiming {
            start_time: ms(start_ms),
            end_time: ms(end_ms),
            start_character_offset: start,
            end_character_offset: end,
        }
    }

    #[test]
    fn default_constructor_is_empty() {
        let t = timeline();
        assert_eq!(t.get_chunk_count(), 0);
        assert!(t.chunks().is_empty());
    }

    #[test]
    fn set_text_content_populates_chunks() {
        let mut t = timeline();
        t.set_text_content(
            &[seg(
                0,
                "First sentence. Second sentence.",
                Speaker::kSpeaker1,
            )],
            None,
        );
        assert_eq!(
            summary(&t),
            pairs(&[("First sentence.", 0), ("Second sentence.", 16)])
        );
        t.clear();
        assert_eq!(t.get_chunk_count(), 0);
        assert!(t.chunks().is_empty());
    }

    #[test]
    fn set_text_content_across_multiple_segments() {
        let mut t = timeline();
        t.set_text_content(
            &[
                seg(0, "First sentence. ", Speaker::kSpeaker1),
                seg(1, "Second sentence.", Speaker::kSpeaker1),
            ],
            None,
        );
        assert_eq!(
            summary(&t),
            pairs(&[("First sentence.", 0), ("Second sentence.", 16)])
        );
    }

    #[test]
    fn clear_resets_timeline_state() {
        let mut t = timeline();
        t.set_text_content(&[seg(0, "Sample sentence.", Speaker::kSpeaker1)], None);
        assert_eq!(t.get_chunk_count(), 1);
        t.clear();
        assert_eq!(t.get_chunk_count(), 0);
        assert!(t.chunks().is_empty());
    }

    #[test]
    fn timeline_position_struct_defaults_and_helpers() {
        let mut pos1 = TimelinePosition::default();
        assert_eq!(pos1.chunk.index, 0);
        assert_eq!(pos1.chunk.start_char_offset, 0);
        assert_eq!(pos1.chunk.end_char_offset, 0);
        assert_eq!(pos1.global_char.start_offset, 0);
        assert_eq!(pos1.global_char.end_offset, 0);
        assert_eq!(pos1.time.start_time, TimeDelta::ZERO);
        assert_eq!(pos1.time.end_time, TimeDelta::ZERO);
        assert_eq!(pos1.time.duration(), TimeDelta::ZERO);
        pos1.time.start_time = ms(100);
        pos1.time.end_time = ms(350);
        assert_eq!(pos1.time.duration(), ms(250));

        let chunk = TextChunk {
            text: &"Hello world.".encode_utf16().collect::<Vec<u16>>(),
            start_code_unit_offset: 20,
            speaker: Speaker::kSpeaker1,
        };
        let pos2 = TimelinePosition::new(2, &chunk, 6, ms(100), ms(350));
        assert_eq!(pos2.chunk.index, 2);
        assert_eq!(pos2.chunk.start_char_offset, 6);
        assert_eq!(pos2.chunk.end_char_offset, 12);
        assert_eq!(pos2.global_char.start_offset, 26);
        assert_eq!(pos2.global_char.end_offset, 32);
        assert_eq!(pos2.time.duration(), ms(250));
    }

    #[test]
    fn resolve_segment_offset_valid() {
        let mut t = timeline();
        t.set_text_content(
            &[seg(
                0,
                "First sentence. Second sentence.",
                Speaker::kSpeaker1,
            )],
            None,
        );
        let pos0 = t.resolve_segment_offset(0, 0).unwrap();
        assert_eq!(pos0.chunk.index, 0);
        assert_eq!(pos0.chunk.start_char_offset, 0);
        assert_eq!(pos0.chunk.end_char_offset, 15);
        assert_eq!(pos0.global_char.start_offset, 0);
        assert_eq!(pos0.global_char.end_offset, 15);
        assert_eq!(pos0.time.start_time, ms(0));
        assert_eq!(pos0.time.end_time, per(15));

        let pos1 = t.resolve_segment_offset(1, 0).unwrap();
        assert_eq!(pos1.chunk.index, 1);
        assert_eq!(pos1.chunk.start_char_offset, 0);
        assert_eq!(pos1.chunk.end_char_offset, 16);
        assert_eq!(pos1.global_char.start_offset, 16);
        assert_eq!(pos1.global_char.end_offset, 32);
        assert_eq!(pos1.time.start_time, per(15));
        assert_eq!(pos1.time.end_time, per(31));
    }

    #[test]
    fn resolve_segment_offset_out_of_bounds() {
        let mut t = timeline();
        assert!(t.resolve_segment_offset(0, 0).is_none());
        t.set_text_content(&[seg(0, "Short.", Speaker::kSpeaker1)], None);
        assert!(t.resolve_segment_offset(1, 0).is_none());
        assert!(t.resolve_segment_offset(0, 7).is_none());
    }

    #[test]
    fn resolve_segment_offset_mid_sentence() {
        let mut t = timeline();
        t.set_text_content(
            &[seg(
                0,
                "First sentence. Second sentence.",
                Speaker::kSpeaker1,
            )],
            None,
        );
        let pos = t.resolve_segment_offset(1, 7).unwrap();
        assert_eq!(pos.chunk.index, 1);
        assert_eq!(pos.chunk.start_char_offset, 7);
        assert_eq!(pos.chunk.end_char_offset, 16);
        assert_eq!(pos.global_char.start_offset, 23);
        assert_eq!(pos.global_char.end_offset, 32);
        assert_eq!(pos.time.start_time, per(15 + 7));
        assert_eq!(pos.time.end_time, per(31));
    }

    #[test]
    fn resolve_segment_offset_mid_sentence_uses_synthesized_word_timings() {
        let mut t = timeline();
        // Chunk 0: "First." [0, 6). Chunk 1: "Hello world again." (global start 7).
        t.set_text_content(
            &[seg(0, "First. Hello world again.", Speaker::kSpeaker1)],
            None,
        );
        let timings = vec![
            word(0, 700, 7, 12),
            word(700, 1100, 13, 18),
            word(1100, 1800, 19, 24),
        ];
        t.update_sentence_duration(1, ms(1800), timings);
        let chunk1_start = per(6);
        let pos_world = t.resolve_segment_offset(1, 6).unwrap();
        assert_eq!(pos_world.time.start_time, chunk1_start + ms(700));
        assert_eq!(pos_world.time.end_time, chunk1_start + ms(1800));
        // Offset 17 is the "." after the last word: every word is skipped.
        let pos_trailing = t.resolve_segment_offset(1, 17).unwrap();
        assert_eq!(pos_trailing.time.start_time, chunk1_start + ms(1800));
    }

    #[test]
    fn resolve_segment_offset_at_chunk_end_equals_chunk_end_time() {
        let mut t = timeline();
        t.set_text_content(
            &[seg(
                0,
                "First sentence. Second sentence.",
                Speaker::kSpeaker1,
            )],
            None,
        );
        let pos = t.resolve_segment_offset(0, 15).unwrap();
        assert_eq!(pos.time.start_time, per(15));
        assert_eq!(pos.time.end_time, per(15));
    }

    #[test]
    fn resolve_segment_offset_across_segments() {
        let mut t = timeline();
        t.set_text_content(
            &[
                seg(0, "Sentence one. ", Speaker::kSpeaker1),
                seg(1, "Sentence two.", Speaker::kSpeaker1),
            ],
            None,
        );
        let pos = t.resolve_segment_offset(1, 0).unwrap();
        assert_eq!(pos.chunk.index, 1);
        assert_eq!(pos.chunk.start_char_offset, 0);
        assert_eq!(pos.chunk.end_char_offset, 13);
        assert_eq!(pos.global_char.start_offset, 14);
        assert_eq!(pos.global_char.end_offset, 27);
        assert_eq!(pos.time.start_time, per(13));
        assert_eq!(pos.time.end_time, per(26));
    }

    #[test]
    fn update_sentence_duration_adjusts_subsequent_chunk_time_offsets() {
        let mut t = timeline();
        t.set_text_content(
            &[seg(0, "Sentence one. Sentence two.", Speaker::kSpeaker1)],
            None,
        );
        // Chunk 0 is 13 chars: estimate 845 ms, actual 1200 ms, deviation +355 ms.
        t.update_sentence_duration(0, ms(1200), Vec::new());
        let pos0 = t.resolve_segment_offset(0, 0).unwrap();
        assert_eq!(pos0.chunk.index, 0);
        assert_eq!(pos0.time.start_time, ms(0));
        assert_eq!(pos0.time.end_time, ms(1200));
        let pos1 = t.resolve_segment_offset(1, 0).unwrap();
        assert_eq!(pos1.chunk.index, 1);
        assert_eq!(pos1.time.start_time, ms(1200));
        assert_eq!(pos1.time.end_time, ms(1200) + per(13));
    }

    #[test]
    fn update_sentence_duration_multiple_chunks() {
        let mut t = timeline();
        t.set_text_content(&[seg(0, "One. Two. Three.", Speaker::kSpeaker1)], None);
        t.update_sentence_duration(0, ms(400), Vec::new());
        t.update_sentence_duration(1, ms(700), Vec::new());
        let pos2 = t.resolve_segment_offset(2, 0).unwrap();
        assert_eq!(pos2.chunk.index, 2);
        assert_eq!(pos2.time.start_time, ms(1100));
        assert_eq!(pos2.time.end_time, ms(1100) + per(6));
    }

    #[test]
    fn update_sentence_duration_overwrites_previous_deviation() {
        let mut t = timeline();
        t.set_text_content(
            &[seg(0, "Sentence one. Sentence two.", Speaker::kSpeaker1)],
            None,
        );
        t.update_sentence_duration(0, ms(500), Vec::new());
        t.update_sentence_duration(0, ms(1000), Vec::new());
        let pos1 = t.resolve_segment_offset(1, 0).unwrap();
        assert_eq!(pos1.chunk.index, 1);
        assert_eq!(pos1.time.start_time, ms(1000));
    }

    #[test]
    fn get_total_duration_is_zero_when_empty() {
        assert_eq!(timeline().get_total_duration(), TimeDelta::ZERO);
    }

    #[test]
    fn get_total_duration_is_character_estimate_before_updates() {
        let mut t = timeline();
        t.set_text_content(
            &[seg(
                0,
                "First sentence. Second sentence.",
                Speaker::kSpeaker1,
            )],
            None,
        );
        assert_eq!(t.get_total_duration(), per(31));
    }

    #[test]
    fn get_total_duration_follows_update_sentence_duration() {
        let mut t = timeline();
        t.set_text_content(
            &[seg(0, "Sentence one. Sentence two.", Speaker::kSpeaker1)],
            None,
        );
        t.update_sentence_duration(1, ms(1200), Vec::new());
        assert_eq!(t.get_total_duration(), per(13) + ms(1200));
        t.update_sentence_duration(1, ms(700), Vec::new());
        assert_eq!(t.get_total_duration(), per(13) + ms(700));
    }

    #[test]
    fn resolve_time_offset_snaps_mid_word_to_word_start() {
        let mut t = timeline();
        t.set_text_content(
            &[seg(
                0,
                "First sentence. Second sentence.",
                Speaker::kSpeaker1,
            )],
            None,
        );
        // 3 chars into "First" snaps back to offset 0.
        let mid_first = per(3);
        let pos_word0 = t.resolve_time_offset(mid_first).unwrap();
        assert_eq!(pos_word0.chunk.index, 0);
        assert_eq!(pos_word0.chunk.start_char_offset, 0);
        assert_eq!(pos_word0.global_char.start_offset, 0);
        assert_eq!(pos_word0.time.start_time, mid_first);
        assert_eq!(pos_word0.time.end_time, per(15));
        // 9 chars into "sentence" snaps back to offset 6.
        let mid_second = per(9);
        let pos_word1 = t.resolve_time_offset(mid_second).unwrap();
        assert_eq!(pos_word1.chunk.index, 0);
        assert_eq!(pos_word1.chunk.start_char_offset, 6);
        assert_eq!(pos_word1.global_char.start_offset, 6);
        assert_eq!(pos_word1.time.start_time, mid_second);
        assert_eq!(pos_word1.time.end_time, per(15));
    }

    #[test]
    fn resolve_time_offset_uses_synthesized_word_timings() {
        let mut t = timeline();
        t.set_text_content(&[seg(0, "Hello world.", Speaker::kSpeaker1)], None);
        let timings = vec![word(0, 700, 0, 5), word(700, 1100, 6, 11)];
        t.update_sentence_duration(0, ms(1100), timings);
        let pos_hello = t.resolve_time_offset(ms(600)).unwrap();
        assert_eq!(pos_hello.chunk.index, 0);
        assert_eq!(pos_hello.chunk.start_char_offset, 0);
        assert_eq!(pos_hello.global_char.start_offset, 0);
        let pos_world = t.resolve_time_offset(ms(800)).unwrap();
        assert_eq!(pos_world.chunk.index, 0);
        assert_eq!(pos_world.chunk.start_char_offset, 6);
        assert_eq!(pos_world.global_char.start_offset, 6);
    }

    #[test]
    fn resolve_time_offset_uses_word_timings_in_later_chunk_with_collapsed_whitespace() {
        let mut t = timeline();
        t.set_text_content(&[seg(0, "First.   Second word.", Speaker::kSpeaker1)], None);
        assert_eq!(t.get_chunk_count(), 2);
        assert_eq!(t.chunks()[1].start_code_unit_offset, 7);
        let timings = vec![word(0, 300, 7, 13), word(300, 600, 14, 18)];
        t.update_sentence_duration(1, ms(600), timings);
        let pos = t.resolve_time_offset(per(6) + ms(400)).unwrap();
        assert_eq!(pos.chunk.index, 1);
        assert_eq!(pos.chunk.start_char_offset, 7);
        assert_eq!(pos.global_char.start_offset, 14);
    }

    #[test]
    fn resolve_time_offset_negative_or_max_returns_none() {
        let mut t = timeline();
        t.set_text_content(&[seg(0, "Sentence.", Speaker::kSpeaker1)], None);
        assert!(t.resolve_time_offset(TimeDelta::from_secs(-1)).is_none());
        assert!(t.resolve_time_offset(TimeDelta::MAX).is_none());
    }

    #[test]
    fn resolve_time_offset_mid_document() {
        let mut t = timeline();
        t.set_text_content(
            &[
                seg(0, "Sentence one. ", Speaker::kSpeaker1),
                seg(1, "Sentence two is longer.", Speaker::kSpeaker1),
            ],
            None,
        );
        // Chunk 0 has 13 chars. Chunk 1 starts at global 14, and 11 chars into it
        // is "o" of "two", which snaps to "two" at chunk offset 9.
        let target = per(13 + 11);
        let pos = t.resolve_time_offset(target).unwrap();
        assert_eq!(pos.chunk.index, 1);
        assert_eq!(pos.chunk.start_char_offset, 9);
        assert_eq!(pos.global_char.start_offset, 23);
        assert_eq!(pos.time.start_time, target);
    }

    #[test]
    fn resolve_time_offset_exact_boundary_snapping() {
        let mut t = timeline();
        t.set_text_content(
            &[seg(0, "Chunk zero. Chunk one.", Speaker::kSpeaker1)],
            None,
        );
        let pos = t.resolve_time_offset(per(11)).unwrap();
        assert_eq!(pos.chunk.index, 1);
        assert_eq!(pos.chunk.start_char_offset, 0);
        assert_eq!(pos.global_char.start_offset, 12);
        assert_eq!(pos.time.start_time, per(11));
    }

    #[test]
    fn resolve_time_offset_at_exact_document_end_boundary() {
        let mut t = timeline();
        t.set_text_content(&[seg(0, "Only sentence.", Speaker::kSpeaker1)], None);
        let pos = t.resolve_time_offset(per(14)).unwrap();
        assert_eq!(pos.chunk.index, 0);
        assert_eq!(pos.chunk.start_char_offset, 14);
        assert_eq!(pos.global_char.start_offset, 14);
    }

    #[test]
    fn resolve_time_offset_beyond_document_end_clamps_to_end() {
        let mut t = timeline();
        t.set_text_content(&[seg(0, "Only sentence.", Speaker::kSpeaker1)], None);
        let pos = t.resolve_time_offset(per(14 + 10)).unwrap();
        assert_eq!(pos.chunk.index, 0);
        assert_eq!(pos.chunk.start_char_offset, 14);
        assert_eq!(pos.global_char.start_offset, 14);
    }

    #[test]
    fn resolve_time_offset_with_deviations() {
        let mut t = timeline();
        t.set_text_content(
            &[seg(0, "Sentence one. Sentence two.", Speaker::kSpeaker1)],
            None,
        );
        // Chunk 0 grows to 20 chars of estimate, so chunk 1 starts at 20.
        t.update_sentence_duration(0, per(20), Vec::new());
        let pos0 = t.resolve_time_offset(per(16)).unwrap();
        assert_eq!(pos0.chunk.index, 0);
        assert_eq!(pos0.time.start_time, per(16));
        let pos1 = t.resolve_time_offset(per(22)).unwrap();
        assert_eq!(pos1.chunk.index, 1);
        assert_eq!(pos1.time.start_time, per(22));
    }

    #[test]
    fn set_text_content_multi_segment_monotonic_document_offsets() {
        let mut t = timeline();
        t.set_text_content(
            &[
                seg(0, "First sentence. Second sentence! ", Speaker::kSpeaker1),
                seg(1, "Third sentence? Fourth sentence.", Speaker::kSpeaker1),
            ],
            Some("en-US"),
        );
        assert_eq!(
            summary(&t),
            pairs(&[
                ("First sentence.", 0),
                ("Second sentence!", 16),
                ("Third sentence?", 33),
                ("Fourth sentence.", 49),
            ])
        );
    }

    #[test]
    fn set_text_content_interleaved_null_segment() {
        let mut t = timeline();
        t.set_text_content(
            &[
                seg(0, "First sentence.", Speaker::kSpeaker1),
                None,
                seg(1, "Second sentence.", Speaker::kSpeaker1),
            ],
            Some("en-US"),
        );
        assert_eq!(
            summary(&t),
            pairs(&[("First sentence.", 0), ("Second sentence.", 16)])
        );
    }

    #[test]
    fn set_text_content_interleaved_empty_segment() {
        let mut t = timeline();
        t.set_text_content(
            &[
                seg(0, "First sentence.", Speaker::kSpeaker1),
                seg(1, "", Speaker::kSpeaker1),
                seg(2, "Second sentence.", Speaker::kSpeaker1),
            ],
            Some("en-US"),
        );
        assert_eq!(
            summary(&t),
            pairs(&[("First sentence.", 0), ("Second sentence.", 16)])
        );
    }

    #[test]
    fn set_text_content_assigns_joined_trimmed_offsets() {
        let mut t = timeline();
        t.set_text_content(
            &[
                seg(0, "  First sentence.   Second one!  ", Speaker::kSpeaker1),
                seg(1, "   \t\n   ", Speaker::kSpeaker1),
                seg(2, "\nThird.", Speaker::kSpeaker1),
            ],
            Some("en-US"),
        );
        assert_eq!(
            summary(&t),
            pairs(&[("First sentence.", 0), ("Second one!", 16), ("Third.", 28)])
        );
    }

    #[test]
    fn set_text_content_preserves_speaker_per_segment() {
        let mut t = timeline();
        t.set_text_content(
            &[
                seg(
                    0,
                    "Host first sentence. Host second sentence.",
                    Speaker::kSpeaker1,
                ),
                seg(1, "Guest answering.", Speaker::kSpeaker2),
            ],
            Some("en-US"),
        );
        let speakers: Vec<Speaker> = t.chunks().iter().map(|c| c.speaker).collect();
        assert_eq!(
            speakers,
            vec![Speaker::kSpeaker1, Speaker::kSpeaker1, Speaker::kSpeaker2]
        );
        assert_eq!(
            summary(&t),
            pairs(&[
                ("Host first sentence.", 0),
                ("Host second sentence.", 21),
                ("Guest answering.", 43),
            ])
        );
    }
}
