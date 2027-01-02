// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/debug/ttc_session_audio_recorder.h` and `.cc`.
//!
//! The recorder keeps the audio of a TTC session, for debugging, in two streams
//! of 16-bit samples. Each chunk is placed on the session timeline, where the
//! C++ uses sample counts of the stream.
//!
//! The C++ checks that the object is used on one sequence. In Rust the mutating
//! methods take `&mut self`, so that check is the borrow checker's.

use chromium_base::time::TimeDelta;

/// `ttc::TtcSessionAudioRecorder::Stream`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Input,
    Output,
}

/// `TtcSessionAudioRecorder::kInputSampleRate`.
pub const INPUT_SAMPLE_RATE: i64 = 16000;
/// `TtcSessionAudioRecorder::kOutputSampleRate`.
pub const OUTPUT_SAMPLE_RATE: i64 = 24000;
/// `TtcSessionAudioRecorder::kMaxGap`: 300 milliseconds.
pub const MAX_GAP: TimeDelta = TimeDelta::from_millis(300);
/// `TtcSessionAudioRecorder::kMaxRange`: an upper bound on the duration returned
/// by a single `get_range()` call. 15 minutes.
pub const MAX_RANGE: TimeDelta = TimeDelta::from_minutes(15);

/// `TtcSessionAudioRecorder::Placement`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub start: TimeDelta,
    pub end: TimeDelta,
}

/// `TtcSessionAudioRecorder::Chunk`: a chunk of audio as it was appended.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Chunk {
    /// Position on the session timeline, in samples of the stream.
    start: i64,
    samples: Vec<i16>,
}

impl Chunk {
    fn new(start: i64, pcm: &[i16]) -> Self {
        Self {
            start,
            samples: pcm.to_vec(),
        }
    }

    /// `Chunk::end()`.
    fn end(&self) -> i64 {
        self.start
            .saturating_add(i64::try_from(self.samples.len()).unwrap_or(i64::MAX))
    }
}

/// `base::ClampRound<int64_t>`: rounds half away from zero, saturating.
fn clamp_round(value: f64) -> i64 {
    value.round() as i64
}

/// `SamplesToTime()`.
fn samples_to_time(samples: i64, sample_rate: i64) -> TimeDelta {
    let micros = clamp_round(samples as f64 * 1_000_000.0 / sample_rate as f64);
    TimeDelta::from_micros(micros)
}

/// `TimeToSamples()`.
fn time_to_samples(time: TimeDelta, sample_rate: i64) -> i64 {
    clamp_round(time.in_secs_f64() * sample_rate as f64)
}

/// `ttc::TtcSessionAudioRecorder`.
#[derive(Debug)]
pub struct TtcSessionAudioRecorder {
    cap_bytes: usize,
    bytes: usize,
    cap_reached: bool,
    input: Vec<Chunk>,
    output: Vec<Chunk>,
}

impl TtcSessionAudioRecorder {
    /// `TtcSessionAudioRecorder(size_t cap_bytes)`.
    pub fn new(cap_bytes: usize) -> Self {
        Self {
            cap_bytes,
            bytes: 0,
            cap_reached: false,
            input: Vec::new(),
            output: Vec::new(),
        }
    }

    /// `TtcSessionAudioRecorder::SampleRate()`.
    pub fn sample_rate(stream: Stream) -> i64 {
        match stream {
            Stream::Input => INPUT_SAMPLE_RATE,
            Stream::Output => OUTPUT_SAMPLE_RATE,
        }
    }

    fn chunks(&self, stream: Stream) -> &Vec<Chunk> {
        match stream {
            Stream::Input => &self.input,
            Stream::Output => &self.output,
        }
    }

    fn chunks_mut(&mut self, stream: Stream) -> &mut Vec<Chunk> {
        match stream {
            Stream::Input => &mut self.input,
            Stream::Output => &mut self.output,
        }
    }

    /// `Append()`: records `pcm`, which arrived at `arrival_time` on the session
    /// timeline. Returns where the chunk was placed, or `None` if the cap is
    /// reached.
    pub fn append(
        &mut self,
        stream: Stream,
        arrival_time: TimeDelta,
        pcm: &[i16],
    ) -> Option<Placement> {
        if pcm.is_empty() || self.cap_reached {
            return None;
        }
        let size_bytes = pcm.len().saturating_mul(std::mem::size_of::<i16>());
        if size_bytes > self.cap_bytes.saturating_sub(self.bytes) {
            self.cap_reached = true;
            return None;
        }

        let rate = Self::sample_rate(stream);
        let pcm_len = i64::try_from(pcm.len()).unwrap_or(i64::MAX);
        // The chunk was (roughly) captured, or due to start playing, one duration
        // before it arrived.
        let mut start = time_to_samples(arrival_time, rate)
            .saturating_sub(pcm_len)
            .max(0);
        let chunks = self.chunks_mut(stream);
        if let Some(previous_end) = chunks.last().map(Chunk::end) {
            if start <= previous_end.saturating_add(time_to_samples(MAX_GAP, rate)) {
                start = previous_end;
            }
        }

        chunks.push(Chunk::new(start, pcm));
        let end = chunks.last().map_or(start, Chunk::end);
        self.bytes = self.bytes.saturating_add(size_bytes);
        Some(Placement {
            start: samples_to_time(start, rate),
            end: samples_to_time(end, rate),
        })
    }

    /// `DiscardAfter()`: discards the audio of `stream` placed after `time`.
    /// Server audio is placed as if all of it played, so this is for when
    /// playback stopped early, e.g. because the user interrupted the reply.
    pub fn discard_after(&mut self, stream: Stream, time: TimeDelta) {
        let limit = time_to_samples(time.max(TimeDelta::ZERO), Self::sample_rate(stream));
        let mut removed_bytes = 0usize;
        let chunks = self.chunks_mut(stream);
        while chunks.last().is_some_and(|chunk| chunk.start >= limit) {
            if let Some(chunk) = chunks.pop() {
                removed_bytes = removed_bytes.saturating_add(
                    chunk
                        .samples
                        .len()
                        .saturating_mul(std::mem::size_of::<i16>()),
                );
            }
        }
        if let Some(last) = chunks.last_mut() {
            if last.end() > limit {
                let kept = usize::try_from(limit - last.start).unwrap_or(0);
                let dropped = last.samples.len().saturating_sub(kept);
                removed_bytes = removed_bytes
                    .saturating_add(dropped.saturating_mul(std::mem::size_of::<i16>()));
                last.samples.truncate(kept);
                // So that the memory used matches bytes().
                last.samples.shrink_to_fit();
            }
        }
        self.bytes = self.bytes.saturating_sub(removed_bytes);
    }

    /// `GetRange()`: returns the samples of `stream` covering `[start, end)`,
    /// with silence where nothing was recorded. The range is clamped to
    /// `MAX_RANGE` and to the end of the recorded audio; it is empty if no
    /// recorded audio overlaps it.
    pub fn get_range(&self, stream: Stream, start: TimeDelta, end: TimeDelta) -> Vec<i16> {
        let chunks = self.chunks(stream);
        let Some(last) = chunks.last() else {
            return Vec::new();
        };
        let rate = Self::sample_rate(stream);
        let start = start.max(TimeDelta::ZERO);
        // Never allocate beyond the recorded audio: the range comes from the page.
        let end = end
            .min(start + MAX_RANGE)
            .min(samples_to_time(last.end(), rate));
        if end <= start {
            return Vec::new();
        }

        let range_start = time_to_samples(start, rate);
        let range_end = time_to_samples(end, rate);
        // The first chunk that ends after the range starts.
        let first = chunks.partition_point(|chunk| chunk.end() <= range_start);
        let Some(chunk_list) = chunks.get(first..) else {
            return Vec::new();
        };
        if chunk_list
            .first()
            .is_none_or(|chunk| chunk.start >= range_end)
        {
            return Vec::new();
        }

        let len = usize::try_from(range_end - range_start).unwrap_or(0);
        let mut out = vec![0i16; len];
        for chunk in chunk_list {
            if chunk.start >= range_end {
                break;
            }
            let copy_start = chunk.start.max(range_start);
            let copy_end = chunk.end().min(range_end);
            let count = usize::try_from(copy_end - copy_start).unwrap_or(0);
            let dst_at = usize::try_from(copy_start - range_start).unwrap_or(0);
            let src_at = usize::try_from(copy_start - chunk.start).unwrap_or(0);
            if let (Some(dst), Some(src)) = (
                out.get_mut(dst_at..dst_at.saturating_add(count)),
                chunk.samples.get(src_at..src_at.saturating_add(count)),
            ) {
                dst.copy_from_slice(src);
            }
        }
        out
    }

    /// `SegmentRanges()`: the position of each segment of `stream` on the
    /// session timeline.
    pub fn segment_ranges(&self, stream: Stream) -> Vec<Placement> {
        let rate = Self::sample_rate(stream);
        let mut ranges: Vec<Placement> = Vec::new();
        // Chunks start at sample 0 or later, so the first one starts a segment.
        let mut previous_end: i64 = -1;
        for chunk in self.chunks(stream) {
            let end = samples_to_time(chunk.end(), rate);
            match ranges.last_mut() {
                Some(range) if chunk.start == previous_end => range.end = end,
                _ => ranges.push(Placement {
                    start: samples_to_time(chunk.start, rate),
                    end,
                }),
            }
            previous_end = chunk.end();
        }
        ranges
    }

    /// Bytes of audio recorded, which is what the cap applies to.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// The cap on the bytes of audio.
    pub fn cap_bytes(&self) -> usize {
        self.cap_bytes
    }

    /// Whether the cap has been reached, so that no more audio is recorded.
    pub fn cap_reached(&self) -> bool {
        self.cap_reached
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(samples: usize, value: i16) -> Vec<i16> {
        vec![value; samples]
    }

    fn ramp(samples: usize, first: i16) -> Vec<i16> {
        (0..samples).map(|i| first.wrapping_add(i as i16)).collect()
    }

    fn placement(start: TimeDelta, end: TimeDelta) -> Placement {
        Placement { start, end }
    }

    #[test]
    fn contiguous_input_is_one_gapless_segment() {
        let mut recorder = TtcSessionAudioRecorder::new(1 << 20);
        // 100 ms chunks (1600 samples at 16 kHz) arriving with jitter.
        recorder.append(Stream::Input, TimeDelta::from_millis(100), &chunk(1600, 1));
        recorder.append(Stream::Input, TimeDelta::from_millis(230), &chunk(1600, 2));
        recorder.append(Stream::Input, TimeDelta::from_millis(290), &chunk(1600, 3));

        assert_eq!(
            recorder.segment_ranges(Stream::Input),
            vec![placement(TimeDelta::ZERO, TimeDelta::from_millis(300))]
        );

        // Exact samples come back in order.
        let range = recorder.get_range(
            Stream::Input,
            TimeDelta::from_millis(0),
            TimeDelta::from_millis(300),
        );
        assert_eq!(range.len(), 4800);
        assert_eq!(range[0], 1);
        assert_eq!(range[1600], 2);
        assert_eq!(range[4799], 3);
    }

    #[test]
    fn long_gap_starts_new_segment() {
        let mut recorder = TtcSessionAudioRecorder::new(1 << 20);
        recorder.append(Stream::Input, TimeDelta::from_millis(100), &chunk(1600, 1));
        // Arrives 2 s later: a new segment starting one chunk before arrival.
        recorder.append(Stream::Input, TimeDelta::from_millis(2100), &chunk(1600, 2));
        assert_eq!(
            recorder.segment_ranges(Stream::Input),
            vec![
                placement(TimeDelta::ZERO, TimeDelta::from_millis(100)),
                placement(TimeDelta::from_millis(2000), TimeDelta::from_millis(2100)),
            ]
        );

        // The gap is silence.
        let range = recorder.get_range(
            Stream::Input,
            TimeDelta::from_millis(50),
            TimeDelta::from_millis(2050),
        );
        assert_eq!(range.len(), 32000);
        assert!(range[0..800].iter().all(|&s| s == 1));
        assert!(range[800..31200].iter().all(|&s| s == 0));
        assert!(range[31200..32000].iter().all(|&s| s == 2));

        // A range entirely inside the gap has no recorded audio.
        assert!(recorder
            .get_range(
                Stream::Input,
                TimeDelta::from_millis(500),
                TimeDelta::from_millis(1500),
            )
            .is_empty());
    }

    #[test]
    fn output_faster_than_real_time_stays_contiguous() {
        let mut recorder = TtcSessionAudioRecorder::new(1 << 20);
        // Three 100 ms chunks at 24 kHz that all arrive within 10 ms.
        let p1 = recorder.append(
            Stream::Output,
            TimeDelta::from_millis(1000),
            &chunk(2400, 1),
        );
        let p2 = recorder.append(
            Stream::Output,
            TimeDelta::from_millis(1005),
            &chunk(2400, 2),
        );
        let p3 = recorder.append(
            Stream::Output,
            TimeDelta::from_millis(1010),
            &chunk(2400, 3),
        );
        let (Some(p1), Some(p2), Some(p3)) = (p1, p2, p3) else {
            panic!("chunks were not placed");
        };
        assert_eq!(p1.start, TimeDelta::from_millis(900));
        assert_eq!(p2.start, p1.end);
        assert_eq!(p3.end, TimeDelta::from_millis(1200));
        assert_eq!(
            recorder.segment_ranges(Stream::Output),
            vec![placement(
                TimeDelta::from_millis(900),
                TimeDelta::from_millis(1200)
            )]
        );
    }

    #[test]
    fn placements_are_consistent_when_rounded() {
        let mut recorder = TtcSessionAudioRecorder::new(1 << 20);
        // 1 sample at 16 kHz is 62.5 us.
        let p1 = recorder.append(Stream::Input, TimeDelta::from_secs(1), &chunk(1, 1));
        let p2 = recorder.append(Stream::Input, TimeDelta::from_secs(1), &chunk(1, 2));
        let p3 = recorder.append(Stream::Input, TimeDelta::from_secs(1), &chunk(1, 3));
        let (Some(p1), Some(p2), Some(p3)) = (p1, p2, p3) else {
            panic!("chunks were not placed");
        };
        assert_eq!(p1.end, p2.start);
        assert_eq!(p2.end, p3.start);
        assert_eq!(
            recorder.segment_ranges(Stream::Input),
            vec![placement(p1.start, p3.end)]
        );
    }

    #[test]
    fn cap_stops_recording() {
        let mut recorder = TtcSessionAudioRecorder::new(4000);
        assert!(recorder
            .append(Stream::Input, TimeDelta::from_millis(10), &chunk(1000, 1))
            .is_some());
        assert!(recorder
            .append(Stream::Output, TimeDelta::from_millis(10), &chunk(500, 1))
            .is_some());
        // Audio that exactly fills the cap is still accepted.
        assert!(recorder
            .append(Stream::Input, TimeDelta::from_millis(20), &chunk(500, 1))
            .is_some());
        assert_eq!(recorder.bytes(), 4000);
        assert!(!recorder.cap_reached());
        // Any more is not.
        assert!(recorder
            .append(Stream::Input, TimeDelta::from_millis(30), &chunk(1, 1))
            .is_none());
        assert!(recorder.cap_reached());
        assert_eq!(recorder.bytes(), 4000);
        // Nothing more is accepted once the cap is reached, even after discarding.
        recorder.discard_after(Stream::Output, TimeDelta::ZERO);
        assert!(recorder
            .append(Stream::Output, TimeDelta::from_secs(1), &chunk(1, 1))
            .is_none());
    }

    #[test]
    fn cap_counts_recorded_bytes() {
        let mut recorder = TtcSessionAudioRecorder::new(1 << 20);
        recorder.append(Stream::Input, TimeDelta::from_secs(1), &chunk(1600, 1));
        recorder.append(Stream::Output, TimeDelta::from_secs(1), &chunk(2400, 1));
        assert_eq!(recorder.bytes(), (1600 + 2400) * 2);
        assert_eq!(recorder.cap_bytes(), 1 << 20);
    }

    #[test]
    fn reads_across_chunks() {
        let mut recorder = TtcSessionAudioRecorder::new(1 << 20);
        // Two contiguous 100 ms chunks: [0, 100 ms) and [100 ms, 200 ms).
        recorder.append(Stream::Input, TimeDelta::from_millis(100), &ramp(1600, 0));
        recorder.append(
            Stream::Input,
            TimeDelta::from_millis(200),
            &ramp(1600, 1600),
        );
        // [90 ms, 110 ms) = samples 1440..1759, across the chunk boundary.
        let range = recorder.get_range(
            Stream::Input,
            TimeDelta::from_millis(90),
            TimeDelta::from_millis(110),
        );
        assert_eq!(range.len(), 320);
        assert_eq!(range, ramp(320, 1440));
    }

    #[test]
    fn get_range_clamps_and_handles_empty() {
        let recorder = TtcSessionAudioRecorder::new(1 << 20);
        assert!(recorder
            .get_range(
                Stream::Output,
                TimeDelta::from_millis(10),
                TimeDelta::from_millis(5),
            )
            .is_empty());
        // Nothing is recorded, so nothing is allocated, however long the range.
        assert!(recorder
            .get_range(
                Stream::Output,
                TimeDelta::from_millis(-100),
                TimeDelta::from_millis(10),
            )
            .is_empty());
        assert!(recorder
            .get_range(Stream::Input, TimeDelta::ZERO, TimeDelta::from_hours(1))
            .is_empty());
    }

    #[test]
    fn get_range_clamps_to_recorded_audio() {
        let mut recorder = TtcSessionAudioRecorder::new(1 << 20);
        // [0, 100 ms).
        recorder.append(Stream::Input, TimeDelta::from_millis(100), &chunk(1600, 1));
        assert_eq!(
            recorder
                .get_range(Stream::Input, TimeDelta::ZERO, TimeDelta::from_hours(1))
                .len(),
            1600
        );
        assert_eq!(
            recorder
                .get_range(
                    Stream::Input,
                    TimeDelta::from_millis(50),
                    TimeDelta::from_secs(10),
                )
                .len(),
            800
        );
        // After the end of the recorded audio.
        assert!(recorder
            .get_range(
                Stream::Input,
                TimeDelta::from_millis(200),
                TimeDelta::from_millis(300),
            )
            .is_empty());
        // The other stream has nothing recorded.
        assert!(recorder
            .get_range(Stream::Output, TimeDelta::ZERO, TimeDelta::from_hours(1))
            .is_empty());
    }

    #[test]
    fn segment_ranges() {
        let mut recorder = TtcSessionAudioRecorder::new(1 << 20);
        assert!(recorder.segment_ranges(Stream::Input).is_empty());
        recorder.append(Stream::Input, TimeDelta::from_millis(100), &chunk(1600, 1));
        recorder.append(Stream::Input, TimeDelta::from_millis(2100), &chunk(3200, 2));
        assert_eq!(
            recorder.segment_ranges(Stream::Input),
            vec![
                placement(TimeDelta::ZERO, TimeDelta::from_millis(100)),
                placement(TimeDelta::from_millis(1900), TimeDelta::from_millis(2100)),
            ]
        );
    }

    #[test]
    fn partial_range_within_segment() {
        let mut recorder = TtcSessionAudioRecorder::new(1 << 20);
        recorder.append(Stream::Input, TimeDelta::from_millis(100), &ramp(1600, 0));
        // [50 ms, 51 ms) = samples 800..815.
        let range = recorder.get_range(
            Stream::Input,
            TimeDelta::from_millis(50),
            TimeDelta::from_millis(51),
        );
        assert_eq!(range.len(), 16);
        assert_eq!(range.first(), Some(&800));
        assert_eq!(range.last(), Some(&815));
    }

    #[test]
    fn discard_after_clips_interrupted_output() {
        let mut recorder = TtcSessionAudioRecorder::new(1 << 20);
        // Three 100 ms chunks, placed at [900 ms, 1200 ms).
        recorder.append(
            Stream::Output,
            TimeDelta::from_millis(1000),
            &chunk(2400, 1),
        );
        recorder.append(
            Stream::Output,
            TimeDelta::from_millis(1001),
            &chunk(2400, 2),
        );
        recorder.append(
            Stream::Output,
            TimeDelta::from_millis(1002),
            &chunk(2400, 3),
        );

        recorder.discard_after(Stream::Output, TimeDelta::from_millis(1050));

        assert_eq!(
            recorder.segment_ranges(Stream::Output),
            vec![placement(
                TimeDelta::from_millis(900),
                TimeDelta::from_millis(1050)
            )]
        );
        assert_eq!(recorder.bytes(), 3600 * 2);
        let range = recorder.get_range(
            Stream::Output,
            TimeDelta::from_millis(900),
            TimeDelta::from_millis(1200),
        );
        assert_eq!(range.len(), 3600);
        assert!(range[0..2400].iter().all(|&s| s == 1));
        assert!(range[2400..3600].iter().all(|&s| s == 2));

        // The next reply is placed after what was kept.
        recorder.append(
            Stream::Output,
            TimeDelta::from_millis(3000),
            &chunk(2400, 4),
        );
        assert_eq!(
            recorder.segment_ranges(Stream::Output),
            vec![
                placement(TimeDelta::from_millis(900), TimeDelta::from_millis(1050)),
                placement(TimeDelta::from_millis(2900), TimeDelta::from_millis(3000)),
            ]
        );
    }

    #[test]
    fn discard_after_only_affects_later_audio() {
        let mut recorder = TtcSessionAudioRecorder::new(1 << 20);
        // Discarding when nothing is recorded does nothing.
        recorder.discard_after(Stream::Output, TimeDelta::ZERO);

        // [0, 100 ms) and [100 ms, 200 ms).
        recorder.append(Stream::Output, TimeDelta::from_millis(100), &chunk(2400, 1));
        recorder.append(Stream::Output, TimeDelta::from_millis(101), &chunk(2400, 2));
        recorder.append(Stream::Input, TimeDelta::from_millis(100), &chunk(1600, 3));

        // After everything: nothing is discarded.
        recorder.discard_after(Stream::Output, TimeDelta::from_secs(1));
        assert_eq!(recorder.bytes(), (2400 * 2 + 1600) * 2);

        // At a chunk boundary: the later chunk goes, the earlier one stays whole.
        recorder.discard_after(Stream::Output, TimeDelta::from_millis(100));
        assert_eq!(
            recorder.segment_ranges(Stream::Output),
            vec![placement(TimeDelta::ZERO, TimeDelta::from_millis(100))]
        );

        // Before everything: all of it goes, and the other stream is untouched.
        recorder.discard_after(Stream::Output, TimeDelta::ZERO);
        assert!(recorder.segment_ranges(Stream::Output).is_empty());
        assert_eq!(recorder.bytes(), 1600 * 2);
        assert_eq!(
            recorder.segment_ranges(Stream::Input),
            vec![placement(TimeDelta::ZERO, TimeDelta::from_millis(100))]
        );
    }
}
