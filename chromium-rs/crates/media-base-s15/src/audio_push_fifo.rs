// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_push_fifo.h` and `.cc`: a FIFO that re-buffers
//! audio to a desired buffer size, and delivers it through a callback.
//!
//! The trace events and the `DVLOG` messages are not ported.

use std::rc::Rc;

use media_base_s1::audio_bus::AudioBus;

/// The callback that gets each output chunk and its frame count.
pub type PushCallback = Rc<dyn Fn(&AudioBus<'_>, i32)>;

/// Re-buffers audio to a desired buffer size.
///
/// Unlike `AudioFifo` and `AudioBlockFifo`, this FIFO cannot overflow: the
/// output callback runs synchronously, during a call to `push` or `flush`,
/// whenever enough data has arrived. When the input buffers always have the
/// desired size, no copy is made.
pub struct AudioPushFifo {
    // Called synchronously zero, one or several times during a call to `push`
    // to deliver re-buffered audio. `frame_delay` is the position of the first
    // frame of the output, relative to the first frame of the `push` call. If
    // it is negative, the output holds data from a prior call to `push`. If it
    // is zero or positive, the output holds data from the current call.
    callback: PushCallback,
    frames_per_buffer: i32,
    // Queue of frames pending for delivery.
    audio_queue: Option<AudioBus<'static>>,
    queued_frames: i32,
}

impl AudioPushFifo {
    /// Creates a FIFO that delivers re-buffered audio by running `callback`.
    /// Call [`Self::reset`] before the first [`Self::push`].
    pub fn new(callback: PushCallback) -> Self {
        Self {
            callback,
            frames_per_buffer: 0,
            audio_queue: None,
            queued_frames: 0,
        }
    }

    /// Returns the number of frames in each `AudioBus` delivered to the
    /// callback.
    pub fn frames_per_buffer(&self) -> i32 {
        self.frames_per_buffer
    }

    /// Must be called at least once before the first [`Self::push`]. It may be
    /// called later, for example to support a change of audio format.
    ///
    /// # Panics
    ///
    /// Panics when `frames_per_buffer` is not positive.
    pub fn reset(&mut self, frames_per_buffer: i32) {
        assert!(frames_per_buffer > 0);
        self.audio_queue = None;
        self.queued_frames = 0;
        self.frames_per_buffer = frames_per_buffer;
    }

    /// Pushes all frames of every channel of `input_bus` through the FIFO. This
    /// calls the callback zero, one or several times, synchronously. When
    /// `input_bus` has a different channel count than the previous push, the
    /// frames that are queued are dropped.
    ///
    /// # Panics
    ///
    /// Panics when the FIFO has not been reset.
    pub fn push(&mut self, input_bus: &AudioBus<'_>) {
        assert!(self.frames_per_buffer > 0);
        // Fast path: no buffering is required.
        if self.queued_frames == 0 && input_bus.frames() == self.frames_per_buffer {
            (self.callback)(input_bus, 0);
            return;
        }
        // Create the queue when it is needed.
        let channels_differ = self
            .audio_queue
            .as_ref()
            .is_none_or(|queue| queue.channels() != input_bus.channels());
        if channels_differ {
            self.audio_queue = Some(AudioBus::create(
                input_bus.channels(),
                self.frames_per_buffer,
            ));
        }
        // The first sample in the queue is `frame_delay` frames away from the
        // first sample of `input_bus`.
        let mut frame_delay = -self.queued_frames;
        // Fill the queue with frames from `input_bus` and deliver each full
        // batch, until every frame of `input_bus` is consumed.
        let mut input_offset: i32 = 0;
        loop {
            // Fill the queue as far as possible.
            let frames_to_enqueue = (input_bus.frames() - input_offset)
                .min(self.frames_per_buffer - self.queued_frames);
            if frames_to_enqueue > 0 {
                if let Some(queue) = self.audio_queue.as_mut() {
                    input_bus.copy_partial_frames_to(
                        input_offset,
                        frames_to_enqueue,
                        self.queued_frames,
                        queue,
                    );
                }
                self.queued_frames += frames_to_enqueue;
                input_offset += frames_to_enqueue;
            }
            // Deliver the queue when it is full.
            if self.queued_frames == self.frames_per_buffer {
                if let Some(queue) = self.audio_queue.as_ref() {
                    (self.callback)(queue, frame_delay);
                }
                frame_delay += self.frames_per_buffer;
                self.queued_frames = 0;
            }
            if input_offset >= input_bus.frames() {
                break;
            }
        }
    }

    /// Flushes the queued frames, by calling the callback with them and with
    /// the zeroed frames that complete the buffer. Does nothing when no frames
    /// are queued.
    ///
    /// # Panics
    ///
    /// Panics when frames are queued but the queue does not exist, which the
    /// queue creation in `push` rules out.
    pub fn flush(&mut self) {
        if self.queued_frames == 0 {
            return;
        }
        let queued_frames = self.queued_frames;
        let Some(queue) = self.audio_queue.as_mut() else {
            panic!("frames are queued but there is no queue");
        };
        queue.zero_frames_partial(queued_frames, queue.frames() - queued_frames);
        (self.callback)(queue, -queued_frames);
        self.queued_frames = 0;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// One output chunk as the test callback records it.
    #[derive(Clone, Copy, Debug)]
    struct OutputChunkResult {
        first_sample_value: f32,
        last_sample_value: f32,
        frame_delay: i32,
    }

    /// The output sizes that the tests run with: 1 ms, 10 ms and 60 ms at
    /// common sample rates.
    const OUTPUT_CHUNK_SIZES: [i32; 12] =
        [16, 22, 44, 48, 160, 220, 441, 480, 960, 1323, 2646, 2880];

    /// The test fixture. Its callback checks every output chunk, as the C++
    /// `ReceiveAndCheckNextChunk` does.
    struct Fixture {
        output_chunk_size: i32,
        fifo: AudioPushFifo,
        results: Rc<RefCell<Vec<OutputChunkResult>>>,
        rand_seed: u32,
    }

    /// Called by the FIFO to deliver one chunk of audio. Checks that each
    /// sample is the previous sample plus one, with no dropped or duplicated
    /// frames, and records the chunk.
    fn receive_and_check_next_chunk(
        results: &RefCell<Vec<OutputChunkResult>>,
        audio_bus: &AudioBus<'_>,
        frame_delay: i32,
    ) {
        let channel_data = audio_bus.channel(0);
        let frames = audio_bus.frames() as usize;
        let first_sample_value = channel_data[0];
        let result = OutputChunkResult {
            first_sample_value,
            last_sample_value: channel_data[frames - 1],
            frame_delay,
        };
        // Each sample is the previous one plus one.
        for i in 1..frames {
            let expected_value = first_sample_value + i as f32;
            let actual_value = channel_data[i];
            if actual_value != expected_value {
                if actual_value == 0.0 {
                    // This chunk is probably emitted by a flush. Then the
                    // frame delay is negative, and the rest of the bus is zero.
                    assert!(0 > frame_delay);
                    assert!(channel_data[i + 1..].iter().all(|&value| value == 0.0));
                    break;
                } else {
                    assert_eq!(
                        expected_value, actual_value,
                        "Sample at offset {i} is incorrect."
                    );
                }
            }
        }
        results.borrow_mut().push(result);
    }

    impl Fixture {
        fn new(output_chunk_size: i32) -> Self {
            let results = Rc::new(RefCell::new(Vec::new()));
            let callback_results = Rc::clone(&results);
            let mut fifo = AudioPushFifo::new(Rc::new(move |bus: &AudioBus<'_>, frame_delay| {
                receive_and_check_next_chunk(&callback_results, bus, frame_delay);
            }));
            fifo.reset(output_chunk_size);
            assert_eq!(output_chunk_size, fifo.frames_per_buffer());
            Self {
                output_chunk_size,
                fifo,
                results,
                rand_seed: 0x7e110,
            }
        }

        fn result_count(&self) -> usize {
            self.results.borrow().len()
        }

        /// The number of output chunks that are expected after `frames_pushed`
        /// input frames.
        fn expected_output_chunks(&self, frames_pushed: i32) -> usize {
            usize::try_from(frames_pushed / self.output_chunk_size).unwrap_or(0)
        }

        /// The number of `push` calls that give at least three output chunks.
        fn num_push_test_iterations(&self, input_chunk_size: i32) -> i32 {
            3 * std::cmp::max(1, self.output_chunk_size / input_chunk_size)
        }

        /// Pushes constant-sized batches of input samples, and checks that the
        /// input is re-chunked correctly.
        fn run_simple_rechunk_test(&mut self, input_chunk_size: i32) {
            let num_iterations = self.num_push_test_iterations(input_chunk_size);
            let mut sample_value = 0.0_f32;
            let mut audio_bus = AudioBus::create(1, input_chunk_size);
            for i in 0..num_iterations {
                assert_eq!(
                    self.expected_output_chunks(i * input_chunk_size),
                    self.result_count()
                );
                // Fill the audio data with predictable values.
                for sample in audio_bus.channel_mut(0) {
                    *sample = sample_value;
                    sample_value += 1.0;
                }
                self.fifo.push(&audio_bus);
            }
            assert_eq!(
                self.expected_output_chunks(num_iterations * input_chunk_size),
                self.result_count()
            );
            self.check_results_and_flush(num_iterations * input_chunk_size, input_chunk_size);
        }

        /// Checks the first and last samples, and the frame delays, of the
        /// results, then flushes and checks the flushed chunk.
        fn check_results_and_flush(&mut self, frames_pushed: i32, input_chunk_size: i32) {
            let results = self.results.borrow().clone();
            // The first and last samples that were output are the expected ones.
            let Some(first) = results.first().copied() else {
                panic!("no output");
            };
            assert_eq!(0.0, first.first_sample_value);
            let last_value_in_last_chunk = (self.expected_output_chunks(frames_pushed)
                * self.output_chunk_size as usize
                - 1) as f32;
            assert_eq!(
                last_value_in_last_chunk,
                results.last().map_or(f32::NAN, |r| r.last_sample_value)
            );
            // The expected frame delays of the first output chunk (or two).
            if input_chunk_size < self.output_chunk_size {
                let num_queued_before_first_output =
                    ((self.output_chunk_size - 1) / input_chunk_size) * input_chunk_size;
                assert_eq!(-num_queued_before_first_output, first.frame_delay);
            } else {
                assert_eq!(0, first.frame_delay);
                if input_chunk_size >= 2 * self.output_chunk_size {
                    assert_eq!(self.output_chunk_size, results[1].frame_delay);
                } else {
                    let num_remaining_after_first_output =
                        input_chunk_size - self.output_chunk_size;
                    assert_eq!(-num_remaining_after_first_output, results[1].frame_delay);
                }
            }
            let num_results_before_flush = self.result_count();
            self.fifo.flush();
            let num_results_after_flush = self.result_count();
            if num_results_after_flush > num_results_before_flush {
                let last = self.results.borrow().last().copied();
                let Some(last) = last else {
                    panic!("no flushed chunk");
                };
                assert_ne!(0, last.frame_delay);
                assert!(-self.output_chunk_size < last.frame_delay);
            }
        }

        /// A "random" integer in [begin, end).
        fn get_random_in_range(&mut self, begin: i32, end: i32) -> i32 {
            let len = end - begin;
            let rand_offset = if len == 0 {
                0
            } else {
                self.next_random_int() % len
            };
            begin + rand_offset
        }

        /// A very simple, deterministic LCG, as the C++ test uses (the
        /// generator of `base::RandIntInclusive` is too slow in debug builds).
        fn next_random_int(&mut self) -> i32 {
            self.rand_seed = 1_103_515_245_u32
                .wrapping_mul(self.rand_seed)
                .wrapping_add(12345)
                % (1_u32 << 31);
            i32::try_from(self.rand_seed).unwrap_or(0)
        }
    }

    fn for_each_output_chunk_size(run: impl Fn(&mut Fixture)) {
        for output_chunk_size in OUTPUT_CHUNK_SIZES {
            let mut fixture = Fixture::new(output_chunk_size);
            run(&mut fixture);
        }
    }

    #[test]
    fn push_one_frame_at_a_time() {
        for_each_output_chunk_size(|f| f.run_simple_rechunk_test(1));
    }

    #[test]
    fn push_128_frames_at_a_time() {
        for_each_output_chunk_size(|f| f.run_simple_rechunk_test(128));
    }

    #[test]
    fn push_512_frames_at_a_time() {
        for_each_output_chunk_size(|f| f.run_simple_rechunk_test(512));
    }

    #[test]
    fn push_441_frames_at_a_time() {
        for_each_output_chunk_size(|f| f.run_simple_rechunk_test(441));
    }

    #[test]
    fn push_480_frames_at_a_time() {
        for_each_output_chunk_size(|f| f.run_simple_rechunk_test(480));
    }

    #[test]
    fn push_arbitrary_numbers_of_frames_at_a_time() {
        for_each_output_chunk_size(|f| {
            // The loop runs until 30 iterations have occurred, and there are at
            // least three results.
            const MIN_NUM_ITERATIONS: i32 = 30;
            let mut sample_value = 0.0_f32;
            let mut frames_pushed_so_far = 0;
            let mut i = 0;
            while i < MIN_NUM_ITERATIONS || f.result_count() < 3 {
                assert_eq!(
                    f.expected_output_chunks(frames_pushed_so_far),
                    f.result_count()
                );
                // An AudioBus of a random length, filled with sample values.
                let input_chunk_size = f.get_random_in_range(1, 1920);
                let mut audio_bus = AudioBus::create(1, input_chunk_size);
                for sample in audio_bus.channel_mut(0) {
                    *sample = sample_value;
                    sample_value += 1.0;
                }
                f.fifo.push(&audio_bus);
                frames_pushed_so_far += input_chunk_size;
                i += 1;
            }
            assert_eq!(
                f.expected_output_chunks(frames_pushed_so_far),
                f.result_count()
            );
            let results = f.results.borrow().clone();
            let Some(first) = results.first().copied() else {
                panic!("no output");
            };
            assert_eq!(0.0, first.first_sample_value);
            let last_value_in_last_chunk = (f.expected_output_chunks(frames_pushed_so_far)
                * f.output_chunk_size as usize
                - 1) as f32;
            assert_eq!(
                last_value_in_last_chunk,
                results.last().map_or(f32::NAN, |r| r.last_sample_value)
            );
            let num_results_before_flush = f.result_count();
            f.fifo.flush();
            if f.result_count() > num_results_before_flush {
                let last = f.results.borrow().last().copied();
                let Some(last) = last else {
                    panic!("no flushed chunk");
                };
                assert_ne!(0, last.frame_delay);
                assert!(-f.output_chunk_size < last.frame_delay);
            }
        });
    }
}
