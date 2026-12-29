// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/speech/speech_timestamp_estimator.{h,cc}`.
//!
//! Matches the transcriptions of the speech service with the timestamps of the
//! audio that was sent to it. The three `base::StrongAlias` types of the C++
//! class are the newtypes [`MediaTimestamp`], [`PlaybackDuration`] and
//! [`SpeechTimestamp`]. `CHECK` is an `assert!`, so a violated precondition
//! panics, as it does in C++.
//!
//! `base::circular_deque` is a `VecDeque`.

use std::collections::VecDeque;

use chromium_base::time::TimeDelta;

/// `media::MediaTimestampRange`, from the mojom of speech recognition.
pub use chromium_mojom::media::mojo::mojom::speech_recognition::MediaTimestampRange;

/// `SpeechTimestampEstimator::SpeechTimestamp`: starts at 0 and increases by
/// the playback duration of every buffer sent to the speech service.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct SpeechTimestamp(pub TimeDelta);

/// `SpeechTimestampEstimator::MediaTimestamp`: a timestamp of the originating
/// media.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct MediaTimestamp(pub TimeDelta);

/// `SpeechTimestampEstimator::PlaybackDuration`: a duration of the media that
/// was sent to the speech service.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlaybackDuration(pub TimeDelta);

/// `MediaRanges`.
pub type MediaRanges = Vec<MediaTimestampRange>;

/// `CalculateDuration()`: `end - start`. Panics unless `start < end`.
fn calculate_duration(start: SpeechTimestamp, end: SpeechTimestamp) -> PlaybackDuration {
    assert!(start < end, "CHECK_LT(start, end)");
    PlaybackDuration(end.0 - start.0)
}

/// `IncreaseTimestamp()`. Panics unless `duration` is positive.
fn increase_timestamp(timestamp: MediaTimestamp, duration: PlaybackDuration) -> MediaTimestamp {
    assert!(
        duration.0 > TimeDelta::ZERO,
        "CHECK(duration->is_positive())"
    );
    MediaTimestamp(timestamp.0 + duration.0)
}

/// `SpeechTimestampEstimator::PlaybackChunk`. Pieces of media that were played
/// for a while, and their position in the speech timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackChunk {
    /// Where the chunk starts in the originating media.
    pub media_start: MediaTimestamp,
    /// Where the chunk starts in the speech timeline.
    pub speech_start: SpeechTimestamp,
    /// How long the chunk lasts.
    pub playback_duration: PlaybackDuration,
}

impl PlaybackChunk {
    /// `PlaybackChunk(media_start, current_speech_time)`. The duration starts
    /// at zero.
    pub fn new(media_start: MediaTimestamp, current_speech_time: SpeechTimestamp) -> Self {
        Self {
            media_start,
            speech_start: current_speech_time,
            playback_duration: PlaybackDuration::default(),
        }
    }

    /// `TrimStart()`: moves `media_start` and `speech_start` forward, and
    /// shortens `playback_duration`. Panics unless `duration` is at most the
    /// playback duration. The duration may end up zero.
    pub fn trim_start(&mut self, duration: PlaybackDuration) {
        assert!(
            duration <= self.playback_duration,
            "CHECK_LE(duration, playback_duration)"
        );
        self.media_start.0 += duration.0;
        self.speech_start.0 += duration.0;
        self.playback_duration.0 -= duration.0;
    }

    /// `AddDuration()`: increases `playback_duration`.
    pub fn add_duration(&mut self, duration: PlaybackDuration) {
        self.playback_duration.0 += duration.0;
    }

    /// `MediaEnd()`.
    pub fn media_end(&self) -> MediaTimestamp {
        MediaTimestamp(self.media_start.0 + self.playback_duration.0)
    }

    /// `SpeechEnd()`.
    pub fn speech_end(&self) -> SpeechTimestamp {
        SpeechTimestamp(self.speech_start.0 + self.playback_duration.0)
    }
}

/// `SpeechTimestampEstimator`.
#[derive(Debug, Default)]
pub struct SpeechTimestampEstimator {
    /// Silence skipped since the last `add_playback_start` or `append_duration`.
    /// `None` when there is no running silence.
    running_silence_duration: Option<PlaybackDuration>,
    /// The running length of all audio sent to the speech service.
    current_speech_time: SpeechTimestamp,
    /// The timeline of the media that was sent to the speech service.
    playback_chunks: VecDeque<PlaybackChunk>,
}

impl SpeechTimestampEstimator {
    /// `SpeechTimestampEstimator()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddPlaybackStart()`: marks the start of a new playback. The running
    /// silence is dropped, since no audio was sent during it.
    pub fn add_playback_start(&mut self, media_start_pts: MediaTimestamp) {
        self.playback_chunks.push_back(PlaybackChunk::new(
            media_start_pts,
            self.current_speech_time,
        ));
        self.running_silence_duration = None;
    }

    /// `AppendDuration()`: increases the current speech time, and the duration
    /// of the current playback. Panics unless `duration` is positive.
    pub fn append_duration(&mut self, duration: PlaybackDuration) {
        assert!(
            duration.0 > TimeDelta::ZERO,
            "CHECK(duration->is_positive())"
        );
        // Adjust for silences before moving the current speech time.
        if self.running_silence_duration.is_some() {
            self.adjust_last_media_timestamp_for_silence(self.current_speech_time);
        }
        self.current_speech_time.0 += duration.0;
        if let Some(last) = self.playback_chunks.back_mut() {
            last.add_duration(duration);
        }
    }

    /// `OnSilentMediaDropped()`: called when silent buffers are dropped, so the
    /// media timestamps can be moved forward on the next `append_duration`.
    /// Panics unless `duration` is positive.
    pub fn on_silent_media_dropped(&mut self, duration: PlaybackDuration) {
        assert!(
            duration.0 > TimeDelta::ZERO,
            "CHECK(duration->is_positive())"
        );
        // No media timestamp was received yet, so there is nothing to adjust.
        if self.playback_chunks.is_empty() {
            return;
        }
        match self.running_silence_duration.as_mut() {
            Some(running) => running.0 += duration.0,
            None => self.running_silence_duration = Some(duration),
        }
    }

    /// `AdjustLastMediaTimestampForSilence()`: moves the last media timestamp
    /// forward by the running silence, as a new chunk.
    fn adjust_last_media_timestamp_for_silence(&mut self, current_speech_time: SpeechTimestamp) {
        assert!(
            !self.playback_chunks.is_empty(),
            "CHECK(!playback_chunks_.empty())"
        );
        let silence = self.running_silence_duration.take();
        let silence = silence.unwrap_or_else(|| panic!("CHECK(running_silence_duration_)"));
        let last_end = self
            .playback_chunks
            .back()
            .map(PlaybackChunk::media_end)
            .unwrap_or_default();
        // The first audible timestamp, after the silence.
        let first_audible_timestamp = increase_timestamp(last_end, silence);
        self.playback_chunks.push_back(PlaybackChunk::new(
            first_audible_timestamp,
            current_speech_time,
        ));
    }

    /// `PopFrontUntil()`: removes the chunks in [0, `end_timestamp`), and
    /// splits a partial chunk. Panics unless the invariants of the timeline
    /// hold.
    fn pop_front_until(
        chunks: &mut VecDeque<PlaybackChunk>,
        end_timestamp: SpeechTimestamp,
        current_speech_time: SpeechTimestamp,
    ) {
        assert!(!chunks.is_empty(), "CHECK(!chunks.empty())");
        assert!(
            end_timestamp <= current_speech_time,
            "CHECK_LE(end, current)"
        );
        assert_eq!(
            chunks.back().map(PlaybackChunk::speech_end),
            Some(current_speech_time),
            "CHECK_EQ(chunks.back().SpeechEnd(), current)"
        );
        // Remove all chunks that have ended before `end_timestamp`.
        while chunks
            .front()
            .is_some_and(|c| c.speech_end() < end_timestamp)
        {
            chunks.pop_front();
        }
        // A leftover chunk must remain, even if `end_timestamp` is the current time.
        assert!(!chunks.is_empty(), "CHECK(!chunks.empty())");
        // Partially discard the front chunk, if it starts before `end_timestamp`.
        if let Some(front) = chunks.front_mut() {
            if front.speech_start < end_timestamp {
                let duration = calculate_duration(front.speech_start, end_timestamp);
                front.trim_start(duration);
            }
        }
        assert!(!chunks.is_empty(), "CHECK(!chunks.empty())");
    }

    /// `TakeFrontUntil()`: returns the chunks in [0, `end_timestamp`), and
    /// removes them from `chunks`. A partial chunk is split. Zero-duration
    /// chunks are not returned, except for the split part.
    fn take_front_until(
        chunks: &mut VecDeque<PlaybackChunk>,
        end_timestamp: SpeechTimestamp,
        current_speech_time: SpeechTimestamp,
    ) -> Vec<PlaybackChunk> {
        assert!(!chunks.is_empty(), "CHECK(!chunks.empty())");
        assert!(
            end_timestamp <= current_speech_time,
            "CHECK_LE(end, current)"
        );
        assert_eq!(
            chunks.back().map(PlaybackChunk::speech_end),
            Some(current_speech_time),
            "CHECK_EQ(chunks.back().SpeechEnd(), current)"
        );
        let mut results = Vec::new();
        // Take all complete chunks before `end_timestamp`.
        while chunks
            .front()
            .is_some_and(|c| c.speech_end() < end_timestamp)
        {
            if let Some(front) = chunks.pop_front() {
                // Chunks with no duration are not saved.
                if front.playback_duration.0 != TimeDelta::ZERO {
                    results.push(front);
                }
            }
        }
        // A leftover chunk must remain, even if `end_timestamp` is the current time.
        assert!(!chunks.is_empty(), "CHECK(!chunks.empty())");
        // Split the front chunk at `end_timestamp`, and keep the part before it.
        if let Some(front) = chunks.front_mut() {
            if front.speech_start < end_timestamp {
                let duration = calculate_duration(front.speech_start, end_timestamp);
                let mut front_copy = *front;
                front_copy.playback_duration = duration;
                results.push(front_copy);
                front.trim_start(duration);
            }
        }
        assert!(!chunks.is_empty(), "CHECK(!chunks.empty())");
        results
    }

    /// `TakeTimestampsInRange()`: returns the media ranges of [`start`, `end`),
    /// and discards all data before `start`. Does nothing if the range does not
    /// overlap [0, `current_speech_time`).
    pub fn take_timestamps_in_range(
        &mut self,
        start: SpeechTimestamp,
        end: SpeechTimestamp,
    ) -> MediaRanges {
        // Verify the timestamps and chunks.
        if start >= end || self.playback_chunks.is_empty() {
            return MediaRanges::new();
        }
        // Clamp the inputs.
        let (start, end) = match clamp_range(start, end, self.current_speech_time) {
            Some(range) => range,
            None => return MediaRanges::new(),
        };
        // Trim the front of the queue, from [0, `start`).
        Self::pop_front_until(&mut self.playback_chunks, start, self.current_speech_time);
        // Take the chunks of [`start`, `end`).
        let playbacks =
            Self::take_front_until(&mut self.playback_chunks, end, self.current_speech_time);
        // One chunk is always left over.
        assert!(
            !self.playback_chunks.is_empty(),
            "CHECK(!playback_chunks_.empty())"
        );
        convert_to_media_ranges(&playbacks)
    }

    /// `PeekTimestampsInRange()`: like `take_timestamps_in_range`, but the data
    /// is not discarded.
    pub fn peek_timestamps_in_range(
        &self,
        start: SpeechTimestamp,
        end: SpeechTimestamp,
    ) -> MediaRanges {
        // Verify the timestamps and chunks.
        if start >= end || self.playback_chunks.is_empty() {
            return MediaRanges::new();
        }
        let (start, end) = match clamp_range(start, end, self.current_speech_time) {
            Some(range) => range,
            None => return MediaRanges::new(),
        };
        // Operate on a copy of the chunks.
        let mut chunks_copy = self.playback_chunks.clone();
        Self::pop_front_until(&mut chunks_copy, start, self.current_speech_time);
        let playbacks = Self::take_front_until(&mut chunks_copy, end, self.current_speech_time);
        convert_to_media_ranges(&playbacks)
    }
}

/// Clamps `start` and `end` to [0, `current`]. Returns `None` when the clamped
/// values are equal.
fn clamp_range(
    start: SpeechTimestamp,
    end: SpeechTimestamp,
    current: SpeechTimestamp,
) -> Option<(SpeechTimestamp, SpeechTimestamp)> {
    let zero = SpeechTimestamp(TimeDelta::ZERO);
    let start = start.clamp(zero, current);
    let end = end.clamp(zero, current);
    if start == end {
        None
    } else {
        Some((start, end))
    }
}

/// `ConvertToMediaRanges()`: the media start and end of each chunk.
fn convert_to_media_ranges(playbacks: &[PlaybackChunk]) -> MediaRanges {
    playbacks
        .iter()
        .map(|chunk| MediaTimestampRange {
            start: chunk.media_start.0,
            end: chunk.media_end().0,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `base::Seconds(n)`.
    fn secs(n: i64) -> TimeDelta {
        TimeDelta::from_secs(n)
    }

    fn speech(start: i64, end: i64) -> (SpeechTimestamp, SpeechTimestamp) {
        (SpeechTimestamp(secs(start)), SpeechTimestamp(secs(end)))
    }

    fn media(start: i64, end: i64) -> MediaTimestampRange {
        MediaTimestampRange {
            start: secs(start),
            end: secs(end),
        }
    }

    /// `VerifyRanges()`: the same ranges, each with start before end.
    fn verify_ranges(actual: &MediaRanges, expected: &[MediaTimestampRange]) {
        assert_eq!(actual.as_slice(), expected);
        for range in actual {
            assert!(range.start < range.end);
        }
    }

    /// The fixture of the C++ test, with its helpers.
    #[derive(Default)]
    struct Fixture {
        estimator: SpeechTimestampEstimator,
    }

    impl Fixture {
        fn take_range(&mut self, range: (SpeechTimestamp, SpeechTimestamp)) -> MediaRanges {
            self.estimator.take_timestamps_in_range(range.0, range.1)
        }

        fn take_all_ranges(&mut self) -> MediaRanges {
            // Completely empties the estimator.
            self.take_range(speech(0, 86_400))
        }

        fn peek_range(&self, range: (SpeechTimestamp, SpeechTimestamp)) -> MediaRanges {
            self.estimator.peek_timestamps_in_range(range.0, range.1)
        }

        fn append_duration(&mut self, duration: TimeDelta) {
            self.estimator.append_duration(PlaybackDuration(duration));
        }

        fn skip_silence(&mut self, duration: TimeDelta) {
            self.estimator
                .on_silent_media_dropped(PlaybackDuration(duration));
        }

        fn add_new_playback(&mut self, start: TimeDelta) {
            self.estimator.add_playback_start(MediaTimestamp(start));
        }
    }

    #[test]
    fn no_audio() {
        let mut f = Fixture::default();
        assert!(f.take_all_ranges().is_empty());
    }

    #[test]
    fn no_playback() {
        let mut f = Fixture::default();
        f.append_duration(secs(10));
        assert!(f.take_all_ranges().is_empty());
    }

    #[test]
    fn single_playback_basic() {
        let mut f = Fixture::default();
        // [0s,10s)
        f.add_new_playback(secs(0));
        f.append_duration(secs(10));
        verify_ranges(&f.take_all_ranges(), &[media(0, 10)]);
        // [100s,110s)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        verify_ranges(&f.take_all_ranges(), &[media(100, 110)]);
        // [-1s,9s)
        f.add_new_playback(secs(-1));
        f.append_duration(secs(10));
        verify_ranges(&f.take_all_ranges(), &[media(-1, 9)]);
        // [1s,11s)
        f.add_new_playback(secs(1));
        f.append_duration(secs(10));
        verify_ranges(&f.take_all_ranges(), &[media(1, 11)]);
    }

    #[test]
    fn single_playback_multiple_playback_chunks() {
        let mut f = Fixture::default();
        // [0s,10s) - two chunks
        f.add_new_playback(secs(0));
        f.append_duration(secs(5));
        f.append_duration(secs(5));
        verify_ranges(&f.take_all_ranges(), &[media(0, 10)]);
        // [0s,10s) - ten chunks
        f.add_new_playback(secs(0));
        for _ in 0..10 {
            f.append_duration(secs(1));
        }
        verify_ranges(&f.take_all_ranges(), &[media(0, 10)]);
    }

    #[test]
    fn single_playback_offset_start() {
        let mut f = Fixture::default();
        // "Play" 5s of audio, without playback info.
        f.append_duration(secs(5));
        // Add [100, 110s).
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // Only 5 of the first 10s of playback have playback info.
        verify_ranges(&f.take_range(speech(0, 10)), &[media(100, 105)]);
    }

    #[test]
    fn single_playback_range_limits() {
        let mut f = Fixture::default();
        let playback_seconds = 10;
        // Add [100, 110s).
        f.add_new_playback(secs(100));
        f.append_duration(secs(playback_seconds));
        // Ranges completely outside of [0, 10s) are ignored.
        assert!(f.take_range(speech(-100, -50)).is_empty());
        assert!(f.take_range(speech(1000, 2000)).is_empty());
        // Ranges at the boundary are ignored.
        assert!(f
            .take_range(speech(playback_seconds, 2 * playback_seconds))
            .is_empty());
        // Ranges which include [0, 10s) are allowed.
        verify_ranges(
            &f.take_range(speech(-playback_seconds, 10 * playback_seconds)),
            &[media(100, 110)],
        );
    }

    #[test]
    fn single_playback_append_after_draining_fifo() {
        let mut f = Fixture::default();
        // Add [100, 110s).
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // Take all of the current range, with a huge upper bound.
        let _ = f.take_range(speech(0, 86_400 * 25));
        // Add [110, 120s), without a add_new_playback call.
        f.append_duration(secs(10));
        verify_ranges(&f.take_range(speech(10, 20)), &[media(110, 120)]);
    }

    #[test]
    fn single_playback_partial_ranges() {
        let mut f = Fixture::default();
        // Add [100, 110s).
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        verify_ranges(&f.take_range(speech(0, 5)), &[media(100, 105)]);
        // Getting the same range twice yields nothing.
        assert!(f.take_range(speech(0, 5)).is_empty());
        verify_ranges(&f.take_range(speech(5, 10)), &[media(105, 110)]);
    }

    #[test]
    fn single_playback_later_ranges_discard_previous_ranges() {
        let mut f = Fixture::default();
        // Add [100, 110s).
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // Add [200, 210s).
        f.add_new_playback(secs(200));
        f.append_duration(secs(10));
        verify_ranges(&f.take_range(speech(15, 20)), &[media(205, 210)]);
        // All ranges before 15s are discarded.
        assert!(f.take_range(speech(0, 10)).is_empty());
        assert!(f.take_range(speech(10, 15)).is_empty());
    }

    #[test]
    fn multiple_playbacks_simple() {
        let mut f = Fixture::default();
        // [100s, 110s)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // [120s, 140s)
        f.add_new_playback(secs(120));
        f.append_duration(secs(20));
        // [95s, 105s)
        f.add_new_playback(secs(95));
        f.append_duration(secs(10));
        // [105s, 115s)
        f.add_new_playback(secs(105));
        f.append_duration(secs(10));
        verify_ranges(
            &f.take_all_ranges(),
            &[
                media(100, 110),
                media(120, 140),
                media(95, 105),
                media(105, 115),
            ],
        );
    }

    #[test]
    fn multiple_playbacks_empty_playbacks() {
        let mut f = Fixture::default();
        // A playback without duration.
        f.add_new_playback(secs(60));
        // [100s, 110s)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // More playbacks without duration.
        f.add_new_playback(secs(110));
        f.add_new_playback(secs(50));
        f.add_new_playback(secs(50));
        // [200s, 210s)
        f.add_new_playback(secs(200));
        f.append_duration(secs(10));
        // More playbacks without duration.
        f.add_new_playback(secs(300));
        verify_ranges(&f.take_all_ranges(), &[media(100, 110), media(200, 210)]);
        // This adds [300s, 310s).
        f.append_duration(secs(10));
        verify_ranges(&f.take_all_ranges(), &[media(300, 310)]);
    }

    #[test]
    fn multiple_playbacks_partial_ranges() {
        let mut f = Fixture::default();
        // [100s, 110s)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // [140s, 145s)
        f.add_new_playback(secs(140));
        f.append_duration(secs(5));
        // [100s, 110s)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // 20s of playback from 1s: [101, 110), [140, 145), [100, 106).
        verify_ranges(
            &f.take_range(speech(1, 21)),
            &[media(101, 110), media(140, 145), media(100, 106)],
        );
        // The last second of playback: [109, 110).
        verify_ranges(&f.take_range(speech(24, 25)), &[media(109, 110)]);
    }

    #[test]
    fn silences_simple() {
        let mut f = Fixture::default();
        // [100s, 110s)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // Media time moves to 120s, speech time does not.
        f.skip_silence(secs(10));
        // [120s, 130s)
        f.append_duration(secs(10));
        verify_ranges(
            &f.take_range(speech(0, 20)),
            &[media(100, 110), media(120, 130)],
        );
    }

    #[test]
    fn silences_multiple_chunks() {
        let mut f = Fixture::default();
        // [100s, 110s)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // Media time moves to 120s.
        f.skip_silence(secs(5));
        f.skip_silence(secs(5));
        // [120s, 130s)
        f.append_duration(secs(10));
        verify_ranges(
            &f.take_range(speech(0, 20)),
            &[media(100, 110), media(120, 130)],
        );
    }

    #[test]
    fn silences_end_silence() {
        let mut f = Fixture::default();
        // [100s, 110s)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        f.skip_silence(secs(10));
        // Trailing silence is ignored.
        verify_ranges(&f.take_all_ranges(), &[media(100, 110)]);
    }

    #[test]
    fn silences_start_silence() {
        let mut f = Fixture::default();
        f.skip_silence(secs(10));
        // [100s, 110s)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // Silences before the playback start are ignored.
        verify_ranges(&f.take_all_ranges(), &[media(100, 110)]);
    }

    #[test]
    fn silences_silence_and_duration_before_start() {
        let mut f = Fixture::default();
        f.skip_silence(secs(10));
        f.append_duration(secs(10));
        f.skip_silence(secs(10));
        // [100s, 110s)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // Only 10s of speech time has no media associated with it.
        verify_ranges(&f.take_range(speech(0, 10)), &[]);
        verify_ranges(&f.take_range(speech(10, 20)), &[media(100, 110)]);
    }

    #[test]
    fn silences_take_during_silence() {
        let mut f = Fixture::default();
        // [100s, 110s)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // Media time is 120s.
        f.skip_silence(secs(10));
        // Only the first playback is returned, since silence is not included.
        verify_ranges(&f.take_range(speech(0, 20)), &[media(100, 110)]);
        // Media time is 130s.
        f.skip_silence(secs(10));
        // [130, 140s)
        f.append_duration(secs(10));
        // Media time kept increasing with the silence.
        verify_ranges(&f.take_range(speech(10, 20)), &[media(130, 140)]);
    }

    #[test]
    fn silences_playback_resets_silence_simple() {
        let mut f = Fixture::default();
        // [100s, 110s)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // Media time is 120s.
        f.skip_silence(secs(10));
        // [200s, 210s): discards the silence above.
        f.add_new_playback(secs(200));
        f.append_duration(secs(10));
        verify_ranges(
            &f.take_range(speech(0, 30)),
            &[media(100, 110), media(200, 210)],
        );
    }

    #[test]
    fn silences_playback_resets_silence_multiple_playbacks() {
        let mut f = Fixture::default();
        // [100s, 110s)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // Media time is 120s.
        f.skip_silence(secs(10));
        f.add_new_playback(secs(200));
        // Media time is 210s.
        f.skip_silence(secs(10));
        // Many media start times during the silences.
        f.add_new_playback(secs(300));
        f.add_new_playback(secs(400));
        f.add_new_playback(secs(500));
        // Media time is 510s.
        f.skip_silence(secs(10));
        // [510s, 520s)
        f.append_duration(secs(10));
        verify_ranges(
            &f.take_range(speech(0, 20)),
            &[media(100, 110), media(510, 520)],
        );
    }

    #[test]
    fn peek_timestamps_in_range() {
        let mut f = Fixture::default();
        // [100s, 110s). Speech time [0, 10)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // [140s, 145s). Speech time [10, 15)
        f.add_new_playback(secs(140));
        f.append_duration(secs(5));
        // [100s, 110s). Speech time [15, 25)
        f.add_new_playback(secs(100));
        f.append_duration(secs(10));
        // 1. Peek into [1, 21): [101, 110), [140, 145), [100, 106).
        let expected = [media(101, 110), media(140, 145), media(100, 106)];
        verify_ranges(&f.peek_range(speech(1, 21)), &expected);
        // 2. Peeking again yields the same result.
        verify_ranges(&f.peek_range(speech(1, 21)), &expected);
        // 3. Taking the same range yields the same result.
        verify_ranges(&f.take_range(speech(1, 21)), &expected);
        // 4. After taking, only [21, 25) -> [106, 110) is left.
        verify_ranges(&f.peek_range(speech(0, 100)), &[media(106, 110)]);
    }
}
