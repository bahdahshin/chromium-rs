// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/readaloud/timeline/timeline_position.h`.

use chromium_base::time::TimeDelta;

use crate::readaloud::chunking::text_chunker::TextChunk;

/// A 0-based sentence chunk index and character offset bounds within that
/// chunk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IndexedCharRange {
    pub index: u32,
    pub start_char_offset: u32,
    pub end_char_offset: u32,
}

/// Document-wide cumulative character offset bounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlobalCharRange {
    pub start_offset: usize,
    pub end_offset: usize,
}

/// 1.0x normalized media time bounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimeRange {
    pub start_time: TimeDelta,
    pub end_time: TimeDelta,
}

impl TimeRange {
    /// `TimeRange::duration()`.
    pub fn duration(&self) -> TimeDelta {
        self.end_time - self.start_time
    }
}

/// A coordinate mapping across sentence chunk, document character offset and
/// normalized 1.0x media time domains.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimelinePosition {
    pub chunk: IndexedCharRange,
    pub global_char: GlobalCharRange,
    pub time: TimeRange,
}

impl TimelinePosition {
    /// `TimelinePosition(chunk_index, text_chunk, char_offset_in_chunk,
    /// start_time, end_time)`. The C++ constructor truncates the chunk length
    /// to 32 bits, and the offset sums wrap, as unsigned arithmetic does.
    pub fn new(
        chunk_index: u32,
        text_chunk: &TextChunk<'_>,
        char_offset_in_chunk: u32,
        start_time: TimeDelta,
        end_time: TimeDelta,
    ) -> Self {
        let chunk_len = text_chunk.text.len();
        let base = text_chunk.start_code_unit_offset;
        Self {
            chunk: IndexedCharRange {
                index: chunk_index,
                start_char_offset: char_offset_in_chunk,
                end_char_offset: chunk_len as u32,
            },
            global_char: GlobalCharRange {
                start_offset: base.wrapping_add(char_offset_in_chunk as usize),
                end_offset: base.wrapping_add(chunk_len),
            },
            time: TimeRange {
                start_time,
                end_time,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::readaloud::chunking::text_chunker::TextChunk;
    use chromium_mojom::chrome::common::readaloud::read_aloud::Speaker;

    #[test]
    fn timeline_position_maps_all_domains() {
        let text: Vec<u16> = "Hello world".encode_utf16().collect();
        let chunk = TextChunk {
            text: &text,
            start_code_unit_offset: 20,
            speaker: Speaker::kSpeaker1,
        };
        let position = TimelinePosition::new(
            3,
            &chunk,
            6,
            TimeDelta::from_millis(100),
            TimeDelta::from_millis(400),
        );
        assert_eq!(position.chunk.index, 3);
        assert_eq!(position.chunk.start_char_offset, 6);
        assert_eq!(position.chunk.end_char_offset, 11);
        assert_eq!(position.global_char.start_offset, 26);
        assert_eq!(position.global_char.end_offset, 31);
        assert_eq!(position.time.duration(), TimeDelta::from_millis(300));
    }

    #[test]
    fn default_position_is_zero() {
        let position = TimelinePosition::default();
        assert_eq!(position.chunk, IndexedCharRange::default());
        assert_eq!(position.global_char.end_offset, 0);
        assert_eq!(position.time.duration(), TimeDelta::ZERO);
    }
}
