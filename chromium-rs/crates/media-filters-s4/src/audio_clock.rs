// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/audio_clock.h` and `audio_clock.cc`.
//!
//! `AudioClock` models the queue of audio that the hardware has not yet
//! played, and estimates the media time that is being played.

use chromium_base::time::TimeDelta;
use std::collections::VecDeque;

/// One run of buffered frames that were all written at one playback rate.
#[derive(Clone, Copy, Debug, PartialEq)]
struct AudioData {
    frames: i64,
    playback_rate: f64,
}

/// `media::AudioClock`.
///
/// See the C++ header for usage. Call `wrote_audio` once for each audio
/// rendering callback.
#[derive(Debug)]
pub struct AudioClock {
    start_timestamp: TimeDelta,
    microseconds_per_frame: f64,
    buffered: VecDeque<AudioData>,
    total_buffered_frames: i64,
    // Doubles rather than `TimeDelta`, so that partial microseconds are not
    // lost (http://crbug.com/564604).
    front_timestamp_micros: f64,
    back_timestamp_micros: f64,
}

impl AudioClock {
    /// `base::Time::kMicrosecondsPerSecond`.
    const MICROSECONDS_PER_SECOND: f64 = 1_000_000.0;

    /// `AudioClock(base::TimeDelta start_timestamp, int sample_rate)`.
    pub fn new(start_timestamp: TimeDelta, sample_rate: i32) -> Self {
        let start_micros = start_timestamp.in_micros() as f64;
        Self {
            start_timestamp,
            microseconds_per_frame: Self::MICROSECONDS_PER_SECOND / f64::from(sample_rate),
            buffered: VecDeque::new(),
            total_buffered_frames: 0,
            front_timestamp_micros: start_micros,
            back_timestamp_micros: start_micros,
        }
    }

    /// `front_timestamp()`: the media time at the front of the buffered audio.
    pub fn front_timestamp(&self) -> TimeDelta {
        TimeDelta::from_micros(self.front_timestamp_micros.round() as i64)
    }

    /// `back_timestamp()`: the media time at the back of the buffered audio.
    pub fn back_timestamp(&self) -> TimeDelta {
        TimeDelta::from_micros(self.back_timestamp_micros.round() as i64)
    }

    /// `WroteAudio()`.
    ///
    /// `frames_written` is the amount of audio data scaled to `playback_rate`
    /// that was written. `frames_requested` is the amount of audio data that
    /// the hardware requested. `delay_frames` is the current hardware delay.
    ///
    /// # Panics
    ///
    /// Panics if `frames_written` is negative or greater than
    /// `frames_requested`, if `delay_frames` is negative, or if
    /// `playback_rate` is negative (the C++ `CHECK`s).
    pub fn wrote_audio(
        &mut self,
        frames_written: i32,
        frames_requested: i32,
        delay_frames: i32,
        playback_rate: f64,
    ) {
        assert!(frames_written >= 0);
        assert!(frames_written <= frames_requested);
        assert!(delay_frames >= 0);
        assert!(playback_rate >= 0.0);
        let frames_written = i64::from(frames_written);
        let frames_requested = i64::from(frames_requested);
        let delay_frames = i64::from(delay_frames);

        // First write: initialize buffer with silence.
        if self.start_timestamp.in_micros() as f64 == self.front_timestamp_micros
            && self.buffered.is_empty()
        {
            self.push_buffered_audio_data(delay_frames, 0.0);
        }

        // Move frames from `buffered` into the computed timestamp based on
        // `delay_frames`.
        let frames_played = (self.total_buffered_frames - delay_frames).max(0);
        self.pop_buffered_audio_data(frames_played);
        self.push_buffered_audio_data(frames_written, playback_rate);
        self.push_buffered_audio_data(frames_requested - frames_written, 0.0);

        // The back timestamp is the authoritative source of truth. The front
        // timestamp is based on the range of data buffered, which avoids
        // accumulation errors on the front timestamp.
        self.back_timestamp_micros +=
            frames_written as f64 * playback_rate * self.microseconds_per_frame;

        // Don't let the front timestamp move earlier in time, as could occur
        // due to the delay frames pushed in the first write.
        self.front_timestamp_micros = self
            .front_timestamp_micros
            .max(self.back_timestamp_micros - self.compute_buffered_media_duration_micros());
        debug_assert!(self.front_timestamp_micros >= self.start_timestamp.in_micros() as f64);
        debug_assert!(self.front_timestamp_micros <= self.back_timestamp_micros);
    }

    /// `CompensateForSuspendedWrites()`.
    ///
    /// Call this when `wrote_audio` calls resume after they were suspended,
    /// before the next `wrote_audio`. `delay_frames` primes the clock for the
    /// new initial delay.
    ///
    /// # Panics
    ///
    /// Panics where `wrote_audio` panics.
    pub fn compensate_for_suspended_writes(&mut self, elapsed: TimeDelta, delay_frames: i32) {
        let frames_elapsed =
            (elapsed.in_micros() as f64 / self.microseconds_per_frame).round() as i64;
        // Nothing to do while the played-out audio covers the elapsed time, or
        // when there are no delay frames: the next `wrote_audio` expires
        // everything correctly.
        if frames_elapsed < self.total_buffered_frames || delay_frames == 0 {
            return;
        }

        // Otherwise, flush everything and prime with the delay frames.
        self.wrote_audio(0, 0, 0, 0.0);
        debug_assert!(self.buffered.is_empty());
        self.push_buffered_audio_data(i64::from(delay_frames), 0.0);
    }

    /// `TimeUntilPlayback()`: the amount of wall time until `timestamp` is
    /// played by the audio hardware.
    ///
    /// `timestamp` must be within `front_timestamp()` and `back_timestamp()`.
    pub fn time_until_playback(&self, timestamp: TimeDelta) -> TimeDelta {
        // Use the rounded public accessors, as the caller will likely use
        // the rounded value.
        debug_assert!(timestamp >= self.front_timestamp());
        debug_assert!(timestamp <= self.back_timestamp());

        let mut frames_until_timestamp: i64 = 0;
        let timestamp_us = timestamp.in_micros() as f64;
        let mut media_time_us = self.front_timestamp().in_micros() as f64;

        for buffer in &self.buffered {
            // Leading silence is always accounted prior to anything else.
            if buffer.playback_rate == 0.0 {
                frames_until_timestamp += buffer.frames;
                continue;
            }

            // Upper bound on media time for the current block of frames.
            let delta_us =
                buffer.frames as f64 * buffer.playback_rate * self.microseconds_per_frame;
            let max_media_time_us = media_time_us + delta_us;

            // If the target falls within the current block, scale the frames
            // by the remaining media time. The C++ adds a double to an int64,
            // which truncates the sum.
            if timestamp_us <= max_media_time_us {
                frames_until_timestamp = (frames_until_timestamp as f64
                    + buffer.frames as f64 * (timestamp_us - media_time_us) / delta_us)
                    as i64;
                break;
            }

            media_time_us = max_media_time_us;
            frames_until_timestamp += buffer.frames;
        }

        TimeDelta::from_micros(
            (frames_until_timestamp as f64 * self.microseconds_per_frame).round() as i64,
        )
    }

    /// `ContiguousAudioDataBufferedForTesting()`. Returns `(total,
    /// same_rate_total)`.
    pub fn contiguous_audio_data_buffered_for_testing(&self) -> (TimeDelta, TimeDelta) {
        let mut scaled_frames = 0.0_f64;
        let mut scaled_frames_at_same_rate = 0.0_f64;
        let mut found_silence = false;
        for (i, buffer) in self.buffered.iter().enumerate() {
            if buffer.playback_rate == 0.0 {
                found_silence = true;
                continue;
            }
            // Any buffered silence breaks the contiguous stretch of audio.
            if found_silence {
                break;
            }
            scaled_frames += buffer.frames as f64 * buffer.playback_rate;
            if i == 0 {
                scaled_frames_at_same_rate = scaled_frames;
            }
        }
        (
            TimeDelta::from_micros((scaled_frames * self.microseconds_per_frame) as i64),
            TimeDelta::from_micros(
                (scaled_frames_at_same_rate * self.microseconds_per_frame) as i64,
            ),
        )
    }

    fn push_buffered_audio_data(&mut self, frames: i64, playback_rate: f64) {
        if frames == 0 {
            return;
        }
        self.total_buffered_frames += frames;

        // Avoid creating extra elements where possible.
        if let Some(back) = self.buffered.back_mut() {
            if back.playback_rate == playback_rate {
                back.frames += frames;
                return;
            }
        }
        self.buffered.push_back(AudioData {
            frames,
            playback_rate,
        });
    }

    fn pop_buffered_audio_data(&mut self, mut frames: i64) {
        assert!(frames <= self.total_buffered_frames);
        self.total_buffered_frames -= frames;

        while frames > 0 {
            let Some(front) = self.buffered.front_mut() else {
                break;
            };
            let frames_to_pop = front.frames.min(frames);
            front.frames -= frames_to_pop;
            if front.frames == 0 {
                self.buffered.pop_front();
            }
            frames -= frames_to_pop;
        }

        // The C++ resets the count when nothing is left, because some platforms
        // get into a bad state (crbug.com/413474566).
        if self.buffered.is_empty() {
            self.total_buffered_frames = 0;
        }
    }

    fn compute_buffered_media_duration_micros(&self) -> f64 {
        let mut scaled_frames = 0.0_f64;
        for buffer in &self.buffered {
            scaled_frames += buffer.frames as f64 * buffer.playback_rate;
        }
        scaled_frames * self.microseconds_per_frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    struct Fixture {
        clock: AudioClock,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                clock: AudioClock::new(TimeDelta::ZERO, 10),
            }
        }

        fn wrote_audio(&mut self, written: i32, requested: i32, delay: i32, rate: f64) {
            self.clock.wrote_audio(written, requested, delay, rate);
        }

        fn front_ms(&self) -> i64 {
            self.clock.front_timestamp().in_millis()
        }

        fn back_ms(&self) -> i64 {
            self.clock.back_timestamp().in_millis()
        }

        fn front_days(&self) -> i64 {
            self.clock.front_timestamp().in_days()
        }

        fn time_until_playback_ms(&self, timestamp_ms: i64) -> i64 {
            self.clock.time_until_playback(ms(timestamp_ms)).in_millis()
        }

        fn contiguous(&self) -> (TimeDelta, TimeDelta) {
            self.clock.contiguous_audio_data_buffered_for_testing()
        }

        fn contiguous_ms(&self) -> i64 {
            self.contiguous().0.in_millis()
        }

        fn contiguous_same_rate_ms(&self) -> i64 {
            self.contiguous().1.in_millis()
        }

        fn contiguous_days(&self) -> i64 {
            self.contiguous().0.in_days()
        }
    }

    #[test]
    fn front_timestamp_starts_at_start_timestamp() {
        let expected = TimeDelta::from_secs(123);
        let clock = AudioClock::new(expected, 10);
        assert_eq!(expected, clock.front_timestamp());
    }

    #[test]
    fn back_timestamp_starts_at_start_timestamp() {
        let expected = TimeDelta::from_secs(123);
        let clock = AudioClock::new(expected, 10);
        assert_eq!(expected, clock.back_timestamp());
    }

    #[test]
    fn playback() {
        let mut f = Fixture::new();

        // The first write keeps the start timestamp because of the delay.
        f.wrote_audio(10, 10, 20, 1.0);
        assert_eq!(0, f.front_ms());
        assert_eq!(1000, f.back_ms());
        assert_eq!(0, f.contiguous_ms());
        assert_eq!(0, f.contiguous_same_rate_ms());

        // The media time stays at the start timestamp while data is written.
        f.wrote_audio(10, 10, 20, 1.0);
        assert_eq!(0, f.front_ms());
        assert_eq!(2000, f.back_ms());
        assert_eq!(0, f.contiguous_ms());
        assert_eq!(0, f.contiguous_same_rate_ms());

        f.wrote_audio(10, 10, 20, 1.0);
        assert_eq!(0, f.front_ms());
        assert_eq!(3000, f.back_ms());
        assert_eq!(3000, f.contiguous_ms());
        assert_eq!(3000, f.contiguous_same_rate_ms());

        // The media time advances now that the delay is covered.
        f.wrote_audio(10, 10, 20, 1.0);
        assert_eq!(1000, f.front_ms());
        assert_eq!(4000, f.back_ms());
        assert_eq!(3000, f.contiguous_ms());
        assert_eq!(3000, f.contiguous_same_rate_ms());

        f.wrote_audio(10, 10, 20, 1.0);
        assert_eq!(2000, f.front_ms());
        assert_eq!(5000, f.back_ms());
        assert_eq!(3000, f.contiguous_ms());
        assert_eq!(3000, f.contiguous_same_rate_ms());

        // A rate change slows down time.
        f.wrote_audio(10, 10, 20, 0.5);
        assert_eq!(3000, f.front_ms());
        assert_eq!(5500, f.back_ms());
        assert_eq!(2500, f.contiguous_ms());
        assert_eq!(2000, f.contiguous_same_rate_ms());

        f.wrote_audio(10, 10, 20, 0.5);
        assert_eq!(4000, f.front_ms());
        assert_eq!(6000, f.back_ms());
        assert_eq!(2000, f.contiguous_ms());
        assert_eq!(1000, f.contiguous_same_rate_ms());

        f.wrote_audio(10, 10, 20, 0.5);
        assert_eq!(5000, f.front_ms());
        assert_eq!(6500, f.back_ms());
        assert_eq!(1500, f.contiguous_ms());
        assert_eq!(1500, f.contiguous_same_rate_ms());

        f.wrote_audio(10, 10, 20, 0.5);
        assert_eq!(5500, f.front_ms());
        assert_eq!(7000, f.back_ms());
        assert_eq!(1500, f.contiguous_ms());
        assert_eq!(1500, f.contiguous_same_rate_ms());

        // A rate change speeds up time.
        f.wrote_audio(10, 10, 20, 2.0);
        assert_eq!(6000, f.front_ms());
        assert_eq!(9000, f.back_ms());
        assert_eq!(3000, f.contiguous_ms());
        assert_eq!(1000, f.contiguous_same_rate_ms());

        f.wrote_audio(10, 10, 20, 2.0);
        assert_eq!(6500, f.front_ms());
        assert_eq!(11000, f.back_ms());
        assert_eq!(4500, f.contiguous_ms());
        assert_eq!(500, f.contiguous_same_rate_ms());

        f.wrote_audio(10, 10, 20, 2.0);
        assert_eq!(7000, f.front_ms());
        assert_eq!(13000, f.back_ms());
        assert_eq!(6000, f.contiguous_ms());
        assert_eq!(6000, f.contiguous_same_rate_ms());

        f.wrote_audio(10, 10, 20, 2.0);
        assert_eq!(9000, f.front_ms());
        assert_eq!(15000, f.back_ms());
        assert_eq!(6000, f.contiguous_ms());
        assert_eq!(6000, f.contiguous_same_rate_ms());

        // Silence at the end of the stream.
        f.wrote_audio(0, 10, 20, 2.0);
        assert_eq!(11000, f.front_ms());
        assert_eq!(15000, f.back_ms());
        assert_eq!(4000, f.contiguous_ms());
        assert_eq!(4000, f.contiguous_same_rate_ms());

        f.wrote_audio(0, 10, 20, 2.0);
        assert_eq!(13000, f.front_ms());
        assert_eq!(15000, f.back_ms());
        assert_eq!(2000, f.contiguous_ms());
        assert_eq!(2000, f.contiguous_same_rate_ms());

        f.wrote_audio(0, 10, 20, 2.0);
        assert_eq!(15000, f.front_ms());
        assert_eq!(15000, f.back_ms());
        assert_eq!(0, f.contiguous_ms());
        assert_eq!(0, f.contiguous_same_rate_ms());

        // Media time stops increasing.
        f.wrote_audio(0, 10, 20, 2.0);
        assert_eq!(15000, f.front_ms());
        assert_eq!(15000, f.back_ms());
        assert_eq!(0, f.contiguous_ms());
        assert_eq!(0, f.contiguous_same_rate_ms());
    }

    #[test]
    fn alternating_audio_and_silence() {
        let mut f = Fixture::new();

        // Buffer 1: [0, 1000).
        f.wrote_audio(10, 10, 20, 1.0);
        assert_eq!(0, f.front_ms());
        assert_eq!(1000, f.back_ms());
        assert_eq!(0, f.contiguous_ms());

        // Buffer 2: 1000 ms of silence.
        f.wrote_audio(0, 10, 20, 1.0);
        assert_eq!(0, f.front_ms());
        assert_eq!(1000, f.back_ms());
        assert_eq!(0, f.contiguous_ms());

        // Buffer 3: [1000, 2000). Buffer 1 is at the front.
        f.wrote_audio(10, 10, 20, 1.0);
        assert_eq!(0, f.front_ms());
        assert_eq!(2000, f.back_ms());
        assert_eq!(1000, f.contiguous_ms());

        // Buffer 4: 1000 ms of silence. Buffer 1 has been played out.
        f.wrote_audio(0, 10, 20, 1.0);
        assert_eq!(1000, f.front_ms());
        assert_eq!(2000, f.back_ms());
        assert_eq!(0, f.contiguous_ms());

        // Buffer 5: [2000, 3000). Buffer 3 is at the front.
        f.wrote_audio(10, 10, 20, 1.0);
        assert_eq!(1000, f.front_ms());
        assert_eq!(3000, f.back_ms());
        assert_eq!(1000, f.contiguous_ms());
    }

    #[test]
    fn zero_delay() {
        let mut f = Fixture::new();

        // With zero delay the first timestamp is available immediately.
        f.wrote_audio(10, 10, 0, 1.0);
        assert_eq!(0, f.front_ms());
        assert_eq!(1000, f.back_ms());
        assert_eq!(1000, f.contiguous_ms());

        f.wrote_audio(10, 10, 0, 1.0);
        assert_eq!(1000, f.front_ms());
        assert_eq!(2000, f.back_ms());
        assert_eq!(1000, f.contiguous_ms());

        f.wrote_audio(10, 10, 0, 1.0);
        assert_eq!(2000, f.front_ms());
        assert_eq!(3000, f.back_ms());
        assert_eq!(1000, f.contiguous_ms());

        // The same for silence.
        f.wrote_audio(0, 10, 0, 1.0);
        assert_eq!(3000, f.front_ms());
        assert_eq!(3000, f.back_ms());
        assert_eq!(0, f.contiguous_ms());

        f.wrote_audio(0, 10, 0, 1.0);
        assert_eq!(3000, f.front_ms());
        assert_eq!(3000, f.back_ms());
        assert_eq!(0, f.contiguous_ms());
    }

    #[test]
    fn time_until_playback() {
        let mut f = Fixture::new();

        // 20 silence | 10 @ 1x | 10 silence | 10 @ 0.5x | 10 silence | 10 @ 2.0x
        f.wrote_audio(10, 10, 60, 1.0);
        f.wrote_audio(0, 10, 60, 1.0);
        f.wrote_audio(10, 10, 60, 0.5);
        f.wrote_audio(0, 10, 60, 0.5);
        f.wrote_audio(10, 10, 60, 2.0);
        assert_eq!(0, f.front_ms());
        assert_eq!(3500, f.back_ms());
        assert_eq!(0, f.contiguous_ms());

        // Media time zero has to wait for the silence to pass.
        assert_eq!(2000, f.time_until_playback_ms(0));
        assert_eq!(2500, f.time_until_playback_ms(500));
        assert_eq!(3000, f.time_until_playback_ms(1000));
        assert_eq!(4500, f.time_until_playback_ms(1250));
        assert_eq!(5000, f.time_until_playback_ms(1500));
        assert_eq!(6500, f.time_until_playback_ms(2500));
        assert_eq!(7000, f.time_until_playback_ms(3500));
    }

    #[test]
    fn supports_years_worth_of_audio_data() {
        let mut f = Fixture::new();
        let huge_amount_of_frames = i32::MAX;
        let huge = TimeDelta::from_secs(i64::from(huge_amount_of_frames) / 10);
        // Context for the size: about 2485 days.
        assert_eq!(2485, huge.in_days());

        // Zero delay tests the calculation of the current timestamp.
        f.wrote_audio(huge_amount_of_frames, huge_amount_of_frames, 0, 1.0);
        assert_eq!(0, f.front_days());
        assert_eq!(2485, f.contiguous_days());

        f.wrote_audio(huge_amount_of_frames, huge_amount_of_frames, 0, 1.0);
        assert_eq!(huge.in_days(), f.front_days());
        assert_eq!(huge.in_days(), f.contiguous_days());

        f.wrote_audio(huge_amount_of_frames, huge_amount_of_frames, 0, 1.0);
        assert_eq!(huge.mul(2).in_days(), f.front_days());
        assert_eq!(huge.in_days(), f.contiguous_days());

        f.wrote_audio(huge_amount_of_frames, huge_amount_of_frames, 0, 1.0);
        assert_eq!(huge.mul(3).in_days(), f.front_days());
        assert_eq!(huge.in_days(), f.contiguous_days());

        // A huge delay tests the calculation of the buffered data.
        f.wrote_audio(
            huge_amount_of_frames,
            huge_amount_of_frames,
            huge_amount_of_frames,
            1.0,
        );
        assert_eq!(huge.mul(3).in_days(), f.front_days());
        assert_eq!(huge.mul(2).in_days(), f.contiguous_days());
    }

    #[test]
    fn compensate_for_suspended_writes() {
        let mut f = Fixture::new();

        // Buffer 6 seconds of delay and 1 second of audio data.
        f.wrote_audio(10, 10, 60, 1.0);

        // Media time zero waits for the silence to pass.
        let base_time_ms: i64 = 6000;
        assert_eq!(base_time_ms, f.time_until_playback_ms(0));

        // Elapsed frames less than the buffered amount do nothing.
        let delay_frames = 2;
        let mut i: i64 = 1000;
        while i <= base_time_ms {
            f.clock.compensate_for_suspended_writes(ms(i), delay_frames);
            assert_eq!(base_time_ms - (i - 1000), f.time_until_playback_ms(0));
            // Write silence to maintain a 7 s output buffer.
            f.wrote_audio(0, 10, 60, 1.0);
            i += 1000;
        }

        // Exhausting all frames advances the timestamps and primes the buffer
        // with the delay frames.
        f.clock
            .compensate_for_suspended_writes(ms(7000), delay_frames);
        assert_eq!(
            i64::from(delay_frames) * 100,
            f.time_until_playback_ms(1000)
        );
    }

    #[test]
    fn frames_to_time_precision() {
        let mut clock = AudioClock::new(TimeDelta::ZERO, 48000);
        let micros_per_frame = 1_000_000.0 / 48000.0;
        let mut frames_written: i64 = 0;

        // About two hours of data, so that any error has a chance to build up.
        while clock.back_timestamp() <= TimeDelta::from_hours(2) {
            frames_written += 1024;
            clock.wrote_audio(1024, 1024, 0, 1.0);
        }

        // No error may accumulate.
        assert_eq!(
            (frames_written as f64 * micros_per_frame).round() as i64,
            clock.back_timestamp().in_micros()
        );
    }
}
