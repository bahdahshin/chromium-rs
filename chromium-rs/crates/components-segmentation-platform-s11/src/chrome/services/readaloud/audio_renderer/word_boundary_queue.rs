// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/readaloud/audio_renderer/word_boundary_queue.h`
//! and `word_boundary_queue.cc`.
//!
//! The C++ logging of the average delay between a highlight and the audio is
//! not ported.

use std::collections::VecDeque;

use chrome_installer_s1::chrome::services::readaloud::word_timing::WordTiming;
use chromium_base::time::{TimeDelta, TimeTicks};
use media_filters_s4::audio_clock::AudioClock;

/// `readaloud::WordBoundaryQueue`.
///
/// Holds word timings for audio handed to the renderer and predicts the wall
/// clock time when each word starts playing. Timings are in media time, which
/// is the continuous offset since the last [`WordBoundaryQueue::clear`].
///
/// Not thread-safe: callers must serialize access.
#[derive(Debug, Default)]
pub struct WordBoundaryQueue {
    /// Words not dispatched yet, in order, in media time.
    pending_words: VecDeque<WordTiming>,
    /// Duration of the audio enqueued since construction or the last
    /// `Clear()`. Shifts the next segment's timings into media time.
    enqueued_duration: TimeDelta,
    /// The wall time at which the audio clock was last updated.
    anchor_wall_time: TimeTicks,
}

impl WordBoundaryQueue {
    /// `WordBoundaryQueue::kMaxExtrapolation`: the longest `pop_due_word()`
    /// trusts one anchor.
    pub const MAX_EXTRAPOLATION: TimeDelta = TimeDelta::from_millis(200);

    /// `WordBoundaryQueue::WordBoundaryQueue()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `WordBoundaryQueue::Enqueue()`: appends the timings of a segment whose
    /// audio lasts `duration`. `timings` are relative to the start of that
    /// segment.
    pub fn enqueue(&mut self, timings: &[WordTiming], duration: TimeDelta) {
        for timing in timings {
            let mut timing = *timing;
            timing.start_time += self.enqueued_duration;
            timing.end_time += self.enqueued_duration;
            self.pending_words.push_back(timing);
        }
        self.enqueued_duration += duration;
    }

    /// `WordBoundaryQueue::SetAnchorTime()`.
    pub fn set_anchor_time(&mut self, wall_time: TimeTicks) {
        self.anchor_wall_time = wall_time;
    }

    /// `WordBoundaryQueue::PopDueWord()`. Pops the front word if it has
    /// started playing by `wall_now`. Returns `None` if no word is due.
    pub fn pop_due_word(
        &mut self,
        wall_now: TimeTicks,
        clock: &AudioClock,
        rate: f64,
    ) -> Option<WordTiming> {
        let due_time = self.front_word_due_time(wall_now, clock, rate)?;
        if due_time > wall_now {
            return None;
        }
        // The queue is not empty: `front_word_due_time()` returned a time.
        self.pending_words.pop_front()
    }

    /// `WordBoundaryQueue::TimeUntilNextWordDue()`. Returns how long after
    /// `wall_now` the front word starts playing, capped at
    /// [`Self::MAX_EXTRAPOLATION`]. Returns `None` if there is nothing to wait
    /// for.
    pub fn time_until_next_word_due(
        &self,
        wall_now: TimeTicks,
        clock: &AudioClock,
        rate: f64,
    ) -> Option<TimeDelta> {
        let due_time = self.front_word_due_time(wall_now, clock, rate)?;
        let wait = due_time - wall_now;
        Some(clamp_delta(wait, TimeDelta::ZERO, Self::MAX_EXTRAPOLATION))
    }

    /// `WordBoundaryQueue::Clear()`: drops every word and restarts media time
    /// at zero.
    pub fn clear(&mut self) {
        self.pending_words.clear();
        self.enqueued_duration = TimeDelta::ZERO;
        self.anchor_wall_time = TimeTicks::default();
    }

    /// `WordBoundaryQueue::empty()`.
    pub fn is_empty(&self) -> bool {
        self.pending_words.is_empty()
    }

    /// `WordBoundaryQueue::FrontWordDueTime()`: the wall time at which the
    /// front word starts playing, or `None` under the same conditions as
    /// [`Self::time_until_next_word_due`].
    fn front_word_due_time(
        &self,
        wall_now: TimeTicks,
        clock: &AudioClock,
        rate: f64,
    ) -> Option<TimeTicks> {
        let front_word = self.pending_words.front()?;

        // Staleness guard. An old anchor means playback is paused, stalled or
        // finished.
        if wall_now - self.anchor_wall_time > Self::MAX_EXTRAPOLATION {
            return None;
        }

        let start_time = front_word.start_time;
        let front = clock.front_timestamp();
        let back = clock.back_timestamp();

        // 1. Audio is already playing: due immediately.
        if start_time < front {
            return Some(wall_now);
        }

        // 2. Audio is buffered for output: query the clock for the exact
        // playback due time.
        if start_time <= back {
            return Some(self.anchor_wall_time + clock.time_until_playback(start_time));
        }

        // 3. Audio has not been written to the buffer yet: project the due time
        // past the buffer at `rate`.
        if rate <= 0.0 {
            return None;
        }
        let unwritten = start_time - back;
        // C++ `TimeDelta / double` truncates the quotient to microseconds.
        let unwritten_at_rate =
            TimeDelta::from_micros((unwritten.in_micros() as f64 / rate) as i64);
        Some(self.anchor_wall_time + clock.time_until_playback(back) + unwritten_at_rate)
    }
}

/// `std::clamp(value, min, max)` on `TimeDelta`.
fn clamp_delta(value: TimeDelta, min: TimeDelta, max: TimeDelta) -> TimeDelta {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // One frame per millisecond, so frame counts read as milliseconds.
    const SAMPLE_RATE: i32 = 1000;

    fn ms(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    fn make_word(
        start_time: TimeDelta,
        start_character_offset: u32,
        end_character_offset: u32,
    ) -> WordTiming {
        WordTiming {
            start_time,
            end_time: start_time + ms(1),
            start_character_offset,
            end_character_offset,
        }
    }

    // Returns `word` moved `offset` later in media time.
    fn shifted(mut word: WordTiming, offset: TimeDelta) -> WordTiming {
        word.start_time += offset;
        word.end_time += offset;
        word
    }

    struct Fixture {
        queue: WordBoundaryQueue,
        clock: AudioClock,
        anchor_wall_time: TimeTicks,
    }

    impl Fixture {
        fn new() -> Self {
            Fixture {
                queue: WordBoundaryQueue::new(),
                clock: AudioClock::new(TimeDelta::ZERO, SAMPLE_RATE),
                // Arbitrary wall time at which the tests anchor the queue.
                anchor_wall_time: TimeTicks::from_origin(TimeDelta::from_secs(100)),
            }
        }

        // Writes `frames` frames (milliseconds) of audio at `rate` to the
        // clock, as one render with an output delay of `delay_frames`, and
        // anchors the queue.
        fn write_audio(&mut self, frames: i32, rate: f64, delay_frames: i32) {
            self.clock.wrote_audio(frames, frames, delay_frames, rate);
            self.queue.set_anchor_time(self.anchor_wall_time);
        }

        fn write_audio_default(&mut self, frames: i32) {
            self.write_audio(frames, 1.0, 0);
        }

        fn pop(&mut self, now: TimeTicks) -> Option<WordTiming> {
            self.queue.pop_due_word(now, &self.clock, 1.0)
        }

        fn pop_at_rate(&mut self, now: TimeTicks, rate: f64) -> Option<WordTiming> {
            self.queue.pop_due_word(now, &self.clock, rate)
        }

        fn wait(&self, now: TimeTicks) -> Option<TimeDelta> {
            self.queue.time_until_next_word_due(now, &self.clock, 1.0)
        }

        fn wait_at_rate(&self, now: TimeTicks, rate: f64) -> Option<TimeDelta> {
            self.queue.time_until_next_word_due(now, &self.clock, rate)
        }

        fn after(&self, delta: TimeDelta) -> TimeTicks {
            self.anchor_wall_time + delta
        }
    }

    #[test]
    fn empty_queue_pops_nothing() {
        let mut f = Fixture::new();
        f.write_audio_default(10);

        assert_eq!(f.pop(f.anchor_wall_time), None);
    }

    #[test]
    fn empty_queue_has_nothing_to_wait_for() {
        let mut f = Fixture::new();
        f.write_audio_default(10);

        assert_eq!(f.wait(f.anchor_wall_time), None);
    }

    #[test]
    fn pops_word_audible_at_anchor() {
        let mut f = Fixture::new();
        let word = make_word(TimeDelta::ZERO, 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(10));
        f.write_audio_default(10);

        assert_eq!(f.pop(f.anchor_wall_time), Some(word));
        assert!(f.queue.is_empty());
    }

    #[test]
    fn pops_word_already_playing_at_anchor() {
        let mut f = Fixture::new();
        let word = make_word(ms(5), 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(40));
        // The second render plays out the first 20 ms, past the word's start.
        f.write_audio_default(20);
        f.write_audio_default(20);
        assert_eq!(f.clock.front_timestamp(), ms(20));

        assert_eq!(f.pop(f.anchor_wall_time), Some(word));
    }

    #[test]
    fn does_not_pop_word_before_it_is_audible() {
        let mut f = Fixture::new();
        let word = make_word(ms(30), 6, 11);
        f.queue.enqueue(std::slice::from_ref(&word), ms(40));
        // Media time 20 ms is audible at the anchor.
        f.write_audio_default(20);
        f.write_audio_default(20);

        // The word becomes audible 10 ms after the anchor.
        assert_eq!(f.pop(f.after(ms(10) - TimeDelta::from_micros(1))), None);
        assert!(!f.queue.is_empty());
    }

    #[test]
    fn time_until_next_word_due_is_relative_to_anchor() {
        let mut f = Fixture::new();
        let word = make_word(ms(30), 6, 11);
        f.queue.enqueue(std::slice::from_ref(&word), ms(40));
        f.write_audio_default(20);
        f.write_audio_default(20);

        assert_eq!(f.wait(f.anchor_wall_time), Some(ms(10)));
    }

    #[test]
    fn pops_word_once_audible_relative_to_anchor() {
        let mut f = Fixture::new();
        let word = make_word(ms(30), 6, 11);
        f.queue.enqueue(std::slice::from_ref(&word), ms(40));
        f.write_audio_default(20);
        f.write_audio_default(20);

        assert_eq!(f.pop(f.after(ms(10))), Some(word));
    }

    #[test]
    fn time_until_next_word_due_is_zero_for_overdue_word() {
        let mut f = Fixture::new();
        let word = make_word(TimeDelta::ZERO, 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(10));
        f.write_audio_default(10);

        assert_eq!(f.wait(f.after(ms(5))), Some(TimeDelta::ZERO));
    }

    #[test]
    fn waits_for_output_delay_before_first_word() {
        // The first write after a start or flush queues the output delay as
        // silence ahead of the audio.
        let mut f = Fixture::new();
        let word = make_word(TimeDelta::ZERO, 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(10));
        f.write_audio(10, 1.0, 50);

        assert_eq!(f.wait(f.anchor_wall_time), Some(ms(50)));
    }

    #[test]
    fn does_not_pop_first_word_during_output_delay() {
        let mut f = Fixture::new();
        let word = make_word(TimeDelta::ZERO, 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(10));
        f.write_audio(10, 1.0, 50);

        assert_eq!(f.pop(f.after(ms(50) - TimeDelta::from_micros(1))), None);
    }

    #[test]
    fn pops_first_word_once_output_delay_has_played() {
        let mut f = Fixture::new();
        let word = make_word(TimeDelta::ZERO, 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(10));
        f.write_audio(10, 1.0, 50);

        assert_eq!(f.pop(f.after(ms(50))), Some(word));
    }

    #[test]
    fn word_in_unwritten_audio_is_due_after_buffered_audio() {
        let mut f = Fixture::new();
        let word = make_word(ms(15), 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(20));
        // 50 ms of silence and 10 ms of audio are buffered; the word starts 5
        // ms into the audio not written yet.
        f.write_audio(10, 1.0, 50);

        assert_eq!(f.wait(f.anchor_wall_time), Some(ms(65)));
    }

    #[test]
    fn word_in_unwritten_audio_is_due_at_playback_rate() {
        let mut f = Fixture::new();
        let word = make_word(ms(30), 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(40));
        f.write_audio(10, 1.0, 0);

        // 10 ms of buffered audio, then 20 ms of media time at 2x take 10 ms.
        assert_eq!(f.wait_at_rate(f.anchor_wall_time, 2.0), Some(ms(20)));
    }

    #[test]
    fn word_in_audio_buffered_at_older_rate_is_due_at_that_rate() {
        let mut f = Fixture::new();
        let word = make_word(ms(5), 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(40));
        // 10 ms of output at 1x, then 10 ms at 2x, both still buffered.
        f.write_audio(10, 1.0, 0);
        f.write_audio(10, 2.0, 10);

        // The word is in the 1x audio, so the current 2x rate doesn't apply.
        assert_eq!(f.wait_at_rate(f.anchor_wall_time, 2.0), Some(ms(5)));
    }

    #[test]
    fn word_in_audio_buffered_at_newer_rate_is_due_at_that_rate() {
        let mut f = Fixture::new();
        let word = make_word(ms(20), 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(40));
        f.write_audio(10, 1.0, 0);
        f.write_audio(10, 2.0, 10);

        // 10 ms of 1x audio, then 10 ms of media time at 2x take 5 ms.
        assert_eq!(f.wait_at_rate(f.anchor_wall_time, 1.0), Some(ms(15)));
    }

    #[test]
    fn shifts_timings_by_duration_enqueued_before() {
        let mut f = Fixture::new();
        let word = make_word(ms(1), 7, 9);
        f.queue.enqueue(&[], ms(10));
        f.queue.enqueue(std::slice::from_ref(&word), ms(10));
        f.write_audio_default(20);

        // 1 ms into the second segment is 11 ms into the media timeline.
        assert_eq!(f.wait(f.anchor_wall_time), Some(ms(11)));
        assert_eq!(f.pop(f.after(ms(11))), Some(shifted(word, ms(10))));
    }

    #[test]
    fn shifts_timings_by_total_duration_of_all_earlier_segments() {
        let mut f = Fixture::new();
        let word = make_word(ms(1), 7, 9);
        f.queue.enqueue(&[], ms(10));
        f.queue.enqueue(&[], ms(20));
        f.queue.enqueue(std::slice::from_ref(&word), ms(10));
        f.write_audio_default(40);

        // 1 ms into the third segment is 31 ms into the media timeline.
        assert_eq!(f.wait(f.anchor_wall_time), Some(ms(31)));
        assert_eq!(f.pop(f.after(ms(31))), Some(shifted(word, ms(30))));
    }

    #[test]
    fn pops_due_words_in_order() {
        let mut f = Fixture::new();
        let words = [make_word(ms(0), 0, 5), make_word(ms(5), 6, 11)];
        f.queue.enqueue(&words, ms(10));
        f.write_audio_default(10);
        let now = f.after(ms(5));

        assert_eq!(f.pop(now), Some(words[0]));
        assert_eq!(f.pop(now), Some(words[1]));
        assert_eq!(f.pop(now), None);
    }

    #[test]
    fn time_until_next_word_due_is_capped_at_max_extrapolation() {
        let mut f = Fixture::new();
        let max = WordBoundaryQueue::MAX_EXTRAPOLATION;
        let word = make_word(max.mul(3), 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), max.mul(4));
        f.write_audio_default(10);

        assert_eq!(f.wait(f.anchor_wall_time), Some(max));
    }

    #[test]
    fn anchor_exactly_max_extrapolation_old_is_not_stale() {
        // A pump that waited the capped time until the next word wakes up
        // exactly kMaxExtrapolation after the anchor, and must still be able to
        // pop.
        let mut f = Fixture::new();
        let max = WordBoundaryQueue::MAX_EXTRAPOLATION;
        let word = make_word(max, 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), max.mul(2));
        f.write_audio_default(10);

        assert_eq!(f.pop(f.after(max)), Some(word));
    }

    #[test]
    fn stale_anchor_pops_nothing() {
        // An anchor older than kMaxExtrapolation means playback is paused or
        // stalled, so even a word that would be due by now is held back.
        let mut f = Fixture::new();
        let max = WordBoundaryQueue::MAX_EXTRAPOLATION;
        let word = make_word(TimeDelta::ZERO, 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(10));
        f.write_audio_default(10);

        assert_eq!(f.pop(f.after(max + TimeDelta::from_micros(1))), None);
        assert!(!f.queue.is_empty());
    }

    #[test]
    fn stale_anchor_has_nothing_to_wait_for() {
        let mut f = Fixture::new();
        let max = WordBoundaryQueue::MAX_EXTRAPOLATION;
        let word = make_word(max.mul(2), 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), max.mul(3));
        f.write_audio_default(10);

        assert_eq!(f.wait(f.after(max + TimeDelta::from_micros(1))), None);
    }

    #[test]
    fn zero_rate_still_pops_word_in_buffered_audio() {
        // Audio already buffered plays out at the rate it was written at.
        let mut f = Fixture::new();
        let word = make_word(ms(5), 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(10));
        f.write_audio_default(10);

        assert_eq!(f.pop_at_rate(f.after(ms(5)), 0.0), Some(word));
    }

    #[test]
    fn zero_rate_has_nothing_to_wait_for_in_unwritten_audio() {
        let mut f = Fixture::new();
        let word = make_word(ms(15), 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(20));
        f.write_audio_default(10);

        assert_eq!(f.wait_at_rate(f.anchor_wall_time, 0.0), None);
    }

    #[test]
    fn negative_rate_has_nothing_to_wait_for_in_unwritten_audio() {
        let mut f = Fixture::new();
        let word = make_word(ms(15), 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(20));
        f.write_audio_default(10);

        assert_eq!(f.wait_at_rate(f.anchor_wall_time, -1.0), None);
    }

    #[test]
    fn clear_drops_pending_words() {
        let mut f = Fixture::new();
        let word = make_word(ms(5), 0, 4);
        f.queue.enqueue(std::slice::from_ref(&word), ms(10));

        f.queue.clear();

        assert!(f.queue.is_empty());
    }

    #[test]
    fn clear_invalidates_anchor() {
        let mut f = Fixture::new();
        f.write_audio_default(10);
        f.queue.clear();
        let word = make_word(TimeDelta::ZERO, 0, 5);
        f.queue.enqueue(std::slice::from_ref(&word), ms(10));

        // No word pops until a new anchor is set after clear().
        assert_eq!(f.pop(f.anchor_wall_time), None);
    }

    #[test]
    fn clear_restarts_media_time_at_zero() {
        let mut f = Fixture::new();
        let word_before_clear = make_word(ms(5), 0, 4);
        f.queue.enqueue(&[], ms(10));
        f.queue
            .enqueue(std::slice::from_ref(&word_before_clear), ms(10));
        f.queue.clear();
        let word = make_word(ms(1), 8, 12);
        f.queue.enqueue(std::slice::from_ref(&word), ms(10));
        f.write_audio_default(10);

        // Not shifted by the 20 ms enqueued before clear().
        assert_eq!(f.pop(f.after(ms(1))), Some(word));
    }
}
