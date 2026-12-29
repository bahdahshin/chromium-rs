// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/services/readaloud/decoded_audio_segment.h` and `.cc`.
//!
//! The C++ class is ref-counted and shared with `scoped_refptr`. Here the
//! callers hold it in an `Rc`. The audio buffer is an `Rc` too, as in
//! `media-base-s6`.

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use media_base_s3::audio_buffer::AudioBuffer;

use crate::chrome::services::readaloud::word_timing::WordTiming;

/// `readaloud::DecodedAudioSegment`. Not copyable or assignable.
pub struct DecodedAudioSegment {
    audio_buffer: Option<Rc<AudioBuffer>>,
    sample_rate: i32,
    duration: TimeDelta,
    word_timings: Vec<WordTiming>,
}

impl DecodedAudioSegment {
    /// `DecodedAudioSegment()`: an empty segment with zero duration.
    pub fn new() -> Self {
        Self {
            audio_buffer: None,
            sample_rate: 0,
            duration: TimeDelta::default(),
            word_timings: Vec::new(),
        }
    }

    /// `DecodedAudioSegment(duration)`: a dummy segment with the given
    /// duration and no audio buffer.
    pub fn with_duration(duration: TimeDelta) -> Self {
        Self {
            duration,
            ..Self::new()
        }
    }

    /// `DecodedAudioSegment(audio_buffer, word_timings)`: a complete segment.
    ///
    /// The C++ code checks in debug builds that the buffer is not the end of
    /// the stream.
    pub fn with_audio_buffer(audio_buffer: Rc<AudioBuffer>, word_timings: Vec<WordTiming>) -> Self {
        debug_assert!(!audio_buffer.end_of_stream());
        Self {
            audio_buffer: Some(audio_buffer),
            sample_rate: 0,
            duration: TimeDelta::default(),
            word_timings,
        }
    }

    /// `audio_buffer()`: the underlying buffer, or `None`.
    pub fn audio_buffer(&self) -> Option<Rc<AudioBuffer>> {
        self.audio_buffer.clone()
    }

    /// `sample_rate()`: the sample rate in Hz.
    pub fn sample_rate(&self) -> i32 {
        match &self.audio_buffer {
            Some(buffer) => buffer.sample_rate(),
            None => self.sample_rate,
        }
    }

    /// `duration()`: the total duration of the segment.
    pub fn duration(&self) -> TimeDelta {
        match &self.audio_buffer {
            Some(buffer) => buffer.duration(),
            None => self.duration,
        }
    }

    /// `word_timings()`: the word markers for sync highlighting.
    pub fn word_timings(&self) -> &[WordTiming] {
        &self.word_timings
    }
}

impl Default for DecodedAudioSegment {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use media_base_s1::channel_layout::ChannelLayout;

    use super::*;

    #[test]
    fn default_constructor() {
        let segment = DecodedAudioSegment::new();
        assert!(segment.audio_buffer().is_none());
        assert_eq!(segment.sample_rate(), 0);
        assert_eq!(segment.duration(), TimeDelta::default());
        assert!(segment.word_timings().is_empty());
    }

    #[test]
    fn duration_constructor() {
        let segment = DecodedAudioSegment::with_duration(TimeDelta::from_millis(500));
        assert!(segment.audio_buffer().is_none());
        assert_eq!(segment.sample_rate(), 0);
        assert_eq!(segment.duration(), TimeDelta::from_millis(500));
        assert!(segment.word_timings().is_empty());
    }

    #[test]
    fn full_constructor() {
        const SAMPLE_RATE: i32 = 44100;
        const CHANNELS: i32 = 2;
        const FRAMES: i32 = 22050;
        let buffer = AudioBuffer::create_empty_buffer(
            ChannelLayout::Stereo,
            CHANNELS,
            SAMPLE_RATE,
            FRAMES,
            TimeDelta::default(),
        );

        let timings = vec![
            WordTiming {
                start_time: TimeDelta::from_millis(0),
                end_time: TimeDelta::from_millis(200),
                start_character_offset: 0,
                end_character_offset: 5,
            },
            WordTiming {
                start_time: TimeDelta::from_millis(200),
                end_time: TimeDelta::from_millis(500),
                start_character_offset: 6,
                end_character_offset: 11,
            },
        ];

        let segment = DecodedAudioSegment::with_audio_buffer(Rc::new(buffer), timings.clone());

        let audio = segment.audio_buffer();
        assert!(audio.is_some());
        let audio = audio.unwrap_or_else(|| Rc::new(AudioBuffer::create_eos_buffer()));
        assert_eq!(CHANNELS, audio.channel_count());
        assert_eq!(FRAMES, audio.frame_count());
        assert_eq!(SAMPLE_RATE, segment.sample_rate());
        assert_eq!(TimeDelta::from_millis(500), segment.duration());
        assert_eq!(segment.word_timings(), timings.as_slice());
    }
}
