// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/gpu/hrd_buffer.h` and `media/gpu/hrd_buffer.cc`: the model of the
//! Hypothetical Reference Decoder (HRD) buffer, a leaky bucket that the H.264
//! rate controller fills with the encoded frames.

use chromium_base::time::TimeDelta;
use media_gpu_s1::h264_rate_control_util::clamped_timestamp_diff;

/// `kMaxBufferFullness`: the buffer fullness is capped at 1.5 times the buffer
/// size when `cap_buffer_fullness` is set.
const K_MAX_BUFFER_FULLNESS: f32 = 1.5;

/// `base::Time::kMicrosecondsPerSecond`.
const K_MICROSECONDS_PER_SECOND: i64 = 1_000_000;

/// `base::TimeDelta::InMillisecondsF()` for a finite delta.
fn in_milliseconds_f(delta: TimeDelta) -> f64 {
    delta.in_micros() as f64 / 1000.0
}

/// `HRDBuffer`: a model of a leaky bucket, where the data flows out of the
/// buffer at a constant bitrate, while the data is filled in after every
/// encoded frame.
///
/// The encoding loop calls the methods in this order: `shrink` (optional),
/// then `add_frame_bytes` for each frame. Like the C++ class, it cannot be
/// copied.
#[derive(Debug)]
pub struct HRDBuffer {
    /// Number of bytes in the buffer after the last encoded frame has been
    /// added.
    last_frame_buffer_bytes: i32,
    /// Timestamp of the last added frame.
    last_frame_timestamp: TimeDelta,
    /// Current HRD buffer size in bytes.
    buffer_size: usize,
    /// New HRD buffer size in bytes, when the buffer size changes.
    new_buffer_size: usize,
    /// Stream bitrate used in the HRD model, in bits per second.
    avg_bitrate: u32,
    /// Frame overshooting indicator.
    frame_overshooting: bool,
    /// Shrinking duration of the HRD buffer to a new, smaller size.
    shrinking_bucket_wait_time: TimeDelta,
    /// Delta rate used in the buffer size change.
    buffer_size_delta_rate: i32,
    /// Whether the buffer fullness is capped.
    cap_buffer_fullness: bool,
}

impl HRDBuffer {
    /// The basic constructor. `buffer_size` is in bytes, `avg_bitrate` is in
    /// bits per second. Buffer fullness is capped for desktop sources.
    pub fn new(buffer_size: usize, avg_bitrate: u32, cap_buffer_fullness: bool) -> Self {
        let mut buffer = Self::with_state(0, TimeDelta::from_micros(-1), cap_buffer_fullness);
        buffer.set_parameters(buffer_size, avg_bitrate, 0, false);
        buffer
    }

    /// The constructor where the initial internal buffer state is specified:
    /// the bytes in the buffer and the timestamp when the last frame was
    /// added. It is used when an encoding layer is added or removed in the SVC
    /// case.
    pub fn with_last_frame(
        buffer_size: usize,
        avg_bitrate: u32,
        last_frame_buffer_bytes: i32,
        last_frame_timestamp: TimeDelta,
        cap_buffer_fullness: bool,
    ) -> Self {
        let mut buffer = Self::with_state(
            last_frame_buffer_bytes,
            last_frame_timestamp,
            cap_buffer_fullness,
        );
        buffer.set_parameters(buffer_size, avg_bitrate, 0, false);
        buffer
    }

    /// The members with their C++ default values, before `set_parameters`.
    fn with_state(
        last_frame_buffer_bytes: i32,
        last_frame_timestamp: TimeDelta,
        cap_buffer_fullness: bool,
    ) -> Self {
        Self {
            last_frame_buffer_bytes,
            last_frame_timestamp,
            buffer_size: 0,
            new_buffer_size: 0,
            avg_bitrate: 0,
            frame_overshooting: false,
            shrinking_bucket_wait_time: TimeDelta::ZERO,
            buffer_size_delta_rate: 0,
            cap_buffer_fullness,
        }
    }

    /// `buffer_size()`.
    pub fn buffer_size(&self) -> usize {
        self.buffer_size
    }

    /// `average_bitrate()`.
    pub fn average_bitrate(&self) -> u32 {
        self.avg_bitrate
    }

    /// Whether the buffer was overridden when the latest frame bytes were
    /// added to the buffer.
    pub fn frame_overshooting(&self) -> bool {
        self.frame_overshooting
    }

    /// Number of bytes in the buffer after the last encoded frame has been
    /// added.
    pub fn last_frame_buffer_bytes(&self) -> i32 {
        self.last_frame_buffer_bytes
    }

    /// The timestamp of the last added frame.
    pub fn last_frame_timestamp(&self) -> TimeDelta {
        self.last_frame_timestamp
    }

    /// The buffer fullness at the provided time. It is non-negative and equals
    /// zero in the case of buffer undershoot.
    pub fn get_bytes_at_time(&self, timestamp: TimeDelta) -> i32 {
        let elapsed_time = clamped_timestamp_diff(timestamp, self.last_frame_timestamp);
        let max_rate_bytes_per_sec = self.avg_bitrate as f32 / 8.0;
        let max_flow_in_bytes_since_last_frame = max_rate_bytes_per_sec
            / K_MICROSECONDS_PER_SECOND as f32
            * elapsed_time.in_micros() as f32;
        // The C++ static_cast<int> truncates toward zero, as `as` does here.
        let bytes =
            (self.last_frame_buffer_bytes as f32 - max_flow_in_bytes_since_last_frame) as i32;
        bytes.max(0)
    }

    /// Space left in the buffer at the provided time. It is non-negative and
    /// equals zero in the case of buffer undershoot.
    pub fn get_bytes_remaining_at_time(&self, timestamp: TimeDelta) -> i32 {
        // The C++ subtraction is in size_t, and the result is converted to int.
        let bytes_at_time = self.get_bytes_at_time(timestamp) as usize;
        let bytes_remaining = self.buffer_size.wrapping_sub(bytes_at_time) as i32;
        bytes_remaining.max(0)
    }

    /// Sets the HRD buffer main parameters: buffer size and output data
    /// bitrate. `peak_bitrate` and `ease_hrd_reduction` are used in the smooth
    /// size transition, when the buffer size is reduced.
    pub fn set_parameters(
        &mut self,
        buffer_size: usize,
        avg_bitrate: u32,
        peak_bitrate: u32,
        ease_hrd_reduction: bool,
    ) {
        self.new_buffer_size = buffer_size;
        let old_buffer_size = self.buffer_size;
        self.buffer_size = buffer_size;
        self.avg_bitrate = avg_bitrate;

        // Buffer shrinking time is limited to the interval 500 ms - 5 seconds.
        // The limiting values are chosen arbitrarily. Buffer size is changed
        // instantly for the values below 500 ms and the shrinking time is never
        // greater than 5 seconds.
        const MAX_SHRINKING_BUCKET_WAIT_TIME: TimeDelta = TimeDelta::from_secs(5);
        const MIN_SHRINKING_BUCKET_WAIT_TIME: TimeDelta = TimeDelta::from_millis(500);

        let mut wait_time = TimeDelta::ZERO;
        // Check if HRD becomes smaller. If so, gradually converge to the smaller
        // size.
        if self.last_frame_buffer_bytes > 0
            && ease_hrd_reduction
            && old_buffer_size > self.new_buffer_size
        {
            let mut peak_avg_ratio: f32 = 1.0;
            if avg_bitrate > 0 {
                peak_avg_ratio = peak_bitrate as f32 / avg_bitrate as f32;
            }

            // Shrink HRD buffer size over time - the duration depends on the
            // peak to average bitrate ratio.
            let peak_wait = TimeDelta::from_micros(
                ((peak_avg_ratio - 1.0) * K_MICROSECONDS_PER_SECOND as f32) as i64,
            );
            wait_time = wait_time.max(peak_wait);
            wait_time = wait_time.min(MAX_SHRINKING_BUCKET_WAIT_TIME);
            if wait_time > MIN_SHRINKING_BUCKET_WAIT_TIME {
                self.buffer_size_delta_rate = (old_buffer_size - buffer_size) as i32;
                self.buffer_size = old_buffer_size;
            } else {
                // peak_avg_ratio < 1.5, apply new buffer size immediately.
                wait_time = TimeDelta::ZERO;
            }
        }
        self.shrinking_bucket_wait_time = wait_time;
    }

    /// Shrinks the buffer size gradually until it reaches the previously set
    /// buffer size. This method could be called in every encoding cycle.
    pub fn shrink(&mut self, timestamp: TimeDelta) {
        if self.new_buffer_size >= self.buffer_size
            || self.shrinking_bucket_wait_time <= TimeDelta::ZERO
        {
            return;
        }

        let elapsed_time = clamped_timestamp_diff(timestamp, self.last_frame_timestamp);
        let shrink = (in_milliseconds_f(elapsed_time)
            / in_milliseconds_f(self.shrinking_bucket_wait_time)
            * f64::from(self.buffer_size_delta_rate)) as i32;
        // The C++ code subtracts an int from a size_t.
        let target_buffer_size = self.buffer_size.wrapping_sub(shrink as usize);
        self.buffer_size = target_buffer_size.max(self.new_buffer_size);

        self.cap_buffer_bytes();
    }

    /// Adds encoded bytes to the buffer.
    pub fn add_frame_bytes(&mut self, frame_bytes: usize, frame_timestamp: TimeDelta) {
        let buffer_bytes = self.get_bytes_at_time(frame_timestamp);
        // The C++ addition is in size_t, and the result is converted to int.
        let buffer_bytes_new = (buffer_bytes as usize).wrapping_add(frame_bytes) as i32;

        self.frame_overshooting = buffer_bytes_new > self.buffer_size as i32;

        self.last_frame_buffer_bytes = buffer_bytes_new;
        self.last_frame_timestamp = frame_timestamp;

        self.cap_buffer_bytes();
    }

    /// Caps the buffer fullness by discarding any bytes that exceed the maximum
    /// limit. Does nothing unless `cap_buffer_fullness` is set.
    fn cap_buffer_bytes(&mut self) {
        if !self.cap_buffer_fullness {
            return;
        }
        let max_buffer_bytes = (self.buffer_size as f32 * K_MAX_BUFFER_FULLNESS) as i32;
        self.last_frame_buffer_bytes = self.last_frame_buffer_bytes.min(max_buffer_bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const K_COMMON_FPS: i64 = 30;
    const K_COMMON_AVG_BITRATE: u32 = 1_000_000; // bits per second
    const K_COMMON_PEAK_BITRATE: u32 = 2_000_000; // bits per second

    fn common_buffer_delay() -> TimeDelta {
        TimeDelta::from_millis(1000)
    }

    /// The HRD buffer size calculated from the buffer delay.
    fn get_buffer_size_from_delay(avg_bitrate: u32, buffer_delay: TimeDelta) -> usize {
        (f64::from(avg_bitrate) * buffer_delay.in_secs_f64() / 8.0) as usize
    }

    /// The fixture's SetUp: an empty buffer.
    fn new_test_buffer() -> HRDBuffer {
        let buffer = HRDBuffer::new(0, 0, false);
        assert_eq!(0, buffer.buffer_size());
        assert_eq!(0, buffer.average_bitrate());
        buffer
    }

    /// Runs a loop of 60 frames with two intra encoded frames in the sequence.
    /// Returns the index of the last frame.
    fn run_test_sequence(
        buffer: &mut HRDBuffer,
        avg_bitrate: u32,
        fps: i64,
        start_frame_index: i64,
    ) -> i64 {
        // Generate steady encoded frame sizes aligned with the requested
        // bitrate.
        const K_FRAME_COUNT: usize = 60;
        const K_FIRST_INTRA_FRAME_INDEX: usize = 0;
        const K_SECOND_INTRA_FRAME_INDEX: usize = 30;
        let frame_size = (avg_bitrate / 8 / fps as u32) as usize;
        let mut frames = vec![frame_size; K_FRAME_COUNT];
        frames[K_FIRST_INTRA_FRAME_INDEX] *= 3;
        frames[K_SECOND_INTRA_FRAME_INDEX] *= 3;

        let mut timestamp =
            TimeDelta::from_micros(start_frame_index * K_MICROSECONDS_PER_SECOND / fps);
        for encoded_size in frames {
            buffer.shrink(timestamp);
            buffer.add_frame_bytes(encoded_size, timestamp);
            timestamp += TimeDelta::from_micros(K_MICROSECONDS_PER_SECOND / fps);
        }
        start_frame_index + K_FRAME_COUNT as i64
    }

    fn get_buffer_fullness(buffer: &HRDBuffer, timestamp: TimeDelta) -> i64 {
        100 * i64::from(buffer.get_bytes_at_time(timestamp)) / buffer.buffer_size() as i64
    }

    fn timestamp_of_frame(frame_index: i64) -> TimeDelta {
        TimeDelta::from_micros(frame_index * K_MICROSECONDS_PER_SECOND / K_COMMON_FPS)
    }

    // Running a simple sequence of frames and taking a snapshot of the
    // parameters after the last frame is added. The parameters must strictly
    // satisfy the predefined state.
    #[test]
    fn run_basic_buffer_test() {
        const K_EXPECTED_BUFFER_FULLNESS: i64 = 13;
        const K_EXPECTED_BUFFER_BYTES: i32 = 16601;
        const K_EXPECTED_BUFFER_BYTES_REMAINING: i32 = 108399;
        const K_EXPECTED_LAST_FRAME_BUFFER_BYTES: i32 = 20771;
        const K_EXPECTED_FRAME_OVERSHOOTING: bool = false;
        const K_EXPECTED_BUFFER_FULLNESS_BAD_TIMESTAMP: i64 = 16;

        let mut buffer = new_test_buffer();
        let buffer_size = get_buffer_size_from_delay(K_COMMON_AVG_BITRATE, common_buffer_delay());
        buffer.set_parameters(
            buffer_size,
            K_COMMON_AVG_BITRATE,
            K_COMMON_PEAK_BITRATE,
            false,
        );
        assert_eq!(buffer_size, buffer.buffer_size());
        assert_eq!(K_COMMON_AVG_BITRATE, buffer.average_bitrate());

        let start_frame_index = 0;
        let last_frame_index = run_test_sequence(
            &mut buffer,
            K_COMMON_AVG_BITRATE,
            K_COMMON_FPS,
            start_frame_index,
        );

        let timestamp = timestamp_of_frame(last_frame_index);
        assert_eq!(
            K_EXPECTED_BUFFER_FULLNESS,
            get_buffer_fullness(&buffer, timestamp)
        );
        assert_eq!(K_EXPECTED_BUFFER_BYTES, buffer.get_bytes_at_time(timestamp));
        assert_eq!(
            K_EXPECTED_BUFFER_BYTES_REMAINING,
            buffer.get_bytes_remaining_at_time(timestamp)
        );
        assert_eq!(
            K_EXPECTED_LAST_FRAME_BUFFER_BYTES,
            buffer.last_frame_buffer_bytes()
        );
        assert_eq!(K_EXPECTED_FRAME_OVERSHOOTING, buffer.frame_overshooting());

        // Check behavior when invalid timestamp is provided.
        let timestamp = timestamp_of_frame(last_frame_index) - TimeDelta::from_micros(60000);
        assert_eq!(
            K_EXPECTED_BUFFER_FULLNESS_BAD_TIMESTAMP,
            get_buffer_fullness(&buffer, timestamp)
        );
    }

    // The test runs the predefined test sequence three times using different
    // buffer parameters. A snapshot of the buffer state is taken after each
    // sequence run. The snapshot must strictly satisfy the predefined state.
    #[test]
    fn check_buffer_parameter_change() {
        const K_EXPECTED_BUFFER_FULLNESS1: i64 = 13;
        const K_EXPECTED_BUFFER_BYTES1: i32 = 16601;
        const K_EXPECTED_BUFFER_BYTES_REMAINING1: i32 = 108399;
        const K_EXPECTED_LAST_FRAME_BUFFER_BYTES1: i32 = 20771;
        const K_EXPECTED_BUFFER_FULLNESS2: i64 = 0;
        const K_EXPECTED_BUFFER_BYTES2: i32 = 0;
        const K_EXPECTED_BUFFER_BYTES_REMAINING2: i32 = 125000;
        const K_EXPECTED_LAST_FRAME_BUFFER_BYTES2: i32 = 4166;
        const K_EXPECTED_BUFFER_FULLNESS3: i64 = 81;
        const K_EXPECTED_BUFFER_BYTES3: i32 = 101328;
        const K_EXPECTED_BUFFER_BYTES_REMAINING3: i32 = 23672;
        const K_EXPECTED_LAST_FRAME_BUFFER_BYTES3: i32 = 104108;

        let mut buffer = new_test_buffer();
        let buffer_size = get_buffer_size_from_delay(K_COMMON_AVG_BITRATE, common_buffer_delay());
        buffer.set_parameters(
            buffer_size,
            K_COMMON_AVG_BITRATE,
            K_COMMON_PEAK_BITRATE,
            false,
        );
        assert_eq!(buffer_size, buffer.buffer_size());
        assert_eq!(K_COMMON_AVG_BITRATE, buffer.average_bitrate());

        let start_frame_index = 0;
        let last_frame_index = run_test_sequence(
            &mut buffer,
            K_COMMON_AVG_BITRATE,
            K_COMMON_FPS,
            start_frame_index,
        );
        let timestamp = timestamp_of_frame(last_frame_index);
        assert_eq!(
            K_EXPECTED_BUFFER_FULLNESS1,
            get_buffer_fullness(&buffer, timestamp)
        );
        assert_eq!(
            K_EXPECTED_BUFFER_BYTES1,
            buffer.get_bytes_at_time(timestamp)
        );
        assert_eq!(
            K_EXPECTED_BUFFER_BYTES_REMAINING1,
            buffer.get_bytes_remaining_at_time(timestamp)
        );
        assert_eq!(
            K_EXPECTED_LAST_FRAME_BUFFER_BYTES1,
            buffer.last_frame_buffer_bytes()
        );

        // Increase average bitrate 50%.
        buffer.set_parameters(
            buffer_size,
            K_COMMON_AVG_BITRATE * 3 / 2,
            K_COMMON_PEAK_BITRATE * 3 / 2,
            false,
        );
        assert_eq!(buffer_size, buffer.buffer_size());
        assert_eq!(K_COMMON_AVG_BITRATE * 3 / 2, buffer.average_bitrate());

        let start_frame_index = last_frame_index;
        let last_frame_index = run_test_sequence(
            &mut buffer,
            K_COMMON_AVG_BITRATE,
            K_COMMON_FPS,
            start_frame_index,
        );
        let timestamp = timestamp_of_frame(last_frame_index);
        assert_eq!(
            K_EXPECTED_BUFFER_FULLNESS2,
            get_buffer_fullness(&buffer, timestamp)
        );
        assert_eq!(
            K_EXPECTED_BUFFER_BYTES2,
            buffer.get_bytes_at_time(timestamp)
        );
        assert_eq!(
            K_EXPECTED_BUFFER_BYTES_REMAINING2,
            buffer.get_bytes_remaining_at_time(timestamp)
        );
        assert_eq!(
            K_EXPECTED_LAST_FRAME_BUFFER_BYTES2,
            buffer.last_frame_buffer_bytes()
        );

        // Decrease average bitrate 33%.
        buffer.set_parameters(
            buffer_size,
            K_COMMON_AVG_BITRATE * 2 / 3,
            K_COMMON_PEAK_BITRATE * 2 / 3,
            false,
        );
        assert_eq!(buffer_size, buffer.buffer_size());
        assert_eq!(K_COMMON_AVG_BITRATE * 2 / 3, buffer.average_bitrate());

        let start_frame_index = last_frame_index;
        let last_frame_index = run_test_sequence(
            &mut buffer,
            K_COMMON_AVG_BITRATE,
            K_COMMON_FPS,
            start_frame_index,
        );
        let timestamp = timestamp_of_frame(last_frame_index);
        assert_eq!(
            K_EXPECTED_BUFFER_FULLNESS3,
            get_buffer_fullness(&buffer, timestamp)
        );
        assert_eq!(
            K_EXPECTED_BUFFER_BYTES3,
            buffer.get_bytes_at_time(timestamp)
        );
        assert_eq!(
            K_EXPECTED_BUFFER_BYTES_REMAINING3,
            buffer.get_bytes_remaining_at_time(timestamp)
        );
        assert_eq!(
            K_EXPECTED_LAST_FRAME_BUFFER_BYTES3,
            buffer.last_frame_buffer_bytes()
        );
    }

    // The test uses the extended HRD buffer constructor, which initiates the
    // buffer internal state with the provided parameters. After running the
    // first test sequence, a new buffer is created with a predefined state and
    // another sequence is run after that.
    #[test]
    fn check_setting_buffer_state() {
        const K_EXPECTED_BUFFER_FULLNESS1: i64 = 0;
        const K_EXPECTED_BUFFER_BYTES1: i32 = 0;
        const K_EXPECTED_BUFFER_BYTES_REMAINING1: i32 = 125000;
        const K_EXPECTED_LAST_FRAME_BUFFER_BYTES1: i32 = 0;
        const K_EXPECTED_LAST_FRAME_TIMESTAMP1: TimeDelta = TimeDelta::from_micros(-1);
        const K_EXPECTED_BUFFER_FULLNESS2: i64 = 12;
        const K_EXPECTED_BUFFER_BYTES2: i32 = 15875;
        const K_EXPECTED_BUFFER_BYTES_REMAINING2: i32 = 109125;
        const K_EXPECTED_LAST_FRAME_BUFFER_BYTES2: i32 = 20000;
        const K_EXPECTED_LAST_FRAME_TIMESTAMP2: TimeDelta = TimeDelta::from_micros(99000);

        let mut buffer = new_test_buffer();
        let buffer_size = get_buffer_size_from_delay(K_COMMON_AVG_BITRATE, common_buffer_delay());
        buffer.set_parameters(
            buffer_size,
            K_COMMON_AVG_BITRATE,
            K_COMMON_PEAK_BITRATE,
            false,
        );
        assert_eq!(buffer_size, buffer.buffer_size());
        assert_eq!(K_COMMON_AVG_BITRATE, buffer.average_bitrate());

        let timestamp = TimeDelta::from_micros(0);
        assert_eq!(
            K_EXPECTED_BUFFER_FULLNESS1,
            get_buffer_fullness(&buffer, timestamp)
        );
        assert_eq!(
            K_EXPECTED_BUFFER_BYTES1,
            buffer.get_bytes_at_time(timestamp)
        );
        assert_eq!(
            K_EXPECTED_BUFFER_BYTES_REMAINING1,
            buffer.get_bytes_remaining_at_time(timestamp)
        );
        assert_eq!(
            K_EXPECTED_LAST_FRAME_BUFFER_BYTES1,
            buffer.last_frame_buffer_bytes()
        );
        assert_eq!(
            K_EXPECTED_LAST_FRAME_TIMESTAMP1,
            buffer.last_frame_timestamp()
        );

        const K_LAST_FRAME_BUFFER_BYTES2: i32 = 20000;
        const K_CURR_FRAME_TIMESTAMP2: TimeDelta = TimeDelta::from_micros(132000);
        const K_LAST_FRAME_TIMESTAMP2: TimeDelta = TimeDelta::from_micros(99000);
        let buffer = HRDBuffer::with_last_frame(
            buffer_size,
            K_COMMON_AVG_BITRATE,
            K_LAST_FRAME_BUFFER_BYTES2,
            K_LAST_FRAME_TIMESTAMP2,
            false,
        );
        let timestamp = K_CURR_FRAME_TIMESTAMP2;
        assert_eq!(
            K_EXPECTED_BUFFER_FULLNESS2,
            get_buffer_fullness(&buffer, timestamp)
        );
        assert_eq!(
            K_EXPECTED_BUFFER_BYTES2,
            buffer.get_bytes_at_time(timestamp)
        );
        assert_eq!(
            K_EXPECTED_BUFFER_BYTES_REMAINING2,
            buffer.get_bytes_remaining_at_time(timestamp)
        );
        assert_eq!(
            K_EXPECTED_LAST_FRAME_BUFFER_BYTES2,
            buffer.last_frame_buffer_bytes()
        );
        assert_eq!(
            K_EXPECTED_LAST_FRAME_TIMESTAMP2,
            buffer.last_frame_timestamp()
        );
    }

    // Checks the last frame timestamp parameter after a frame is added to the
    // buffer.
    #[test]
    fn check_buffer_last_frame_timestamp() {
        let mut buffer = new_test_buffer();
        let buffer_size = get_buffer_size_from_delay(K_COMMON_AVG_BITRATE, common_buffer_delay());
        buffer.set_parameters(
            buffer_size,
            K_COMMON_AVG_BITRATE,
            K_COMMON_PEAK_BITRATE,
            false,
        );
        assert_eq!(buffer_size, buffer.buffer_size());
        assert_eq!(K_COMMON_AVG_BITRATE, buffer.average_bitrate());

        let timestamp = TimeDelta::from_micros(100000);
        let encoded_size: usize = 10000;
        buffer.add_frame_bytes(encoded_size, timestamp);
        assert_eq!(timestamp, buffer.last_frame_timestamp());
    }

    // Checks the buffer fullness parameter when the size of the buffer is being
    // reduced. The size should follow strictly the predefined buffer size
    // values.
    #[test]
    fn check_buffer_shrinking() {
        const K_FRAME_SEQUENCE_VALUES: [usize; 10] = [10000; 10];
        const K_BUFFER_SHRINKING_VALUES: [usize; 10] = [
            122917, 120834, 118751, 116668, 114585, 112502, 110419, 108336, 106253, 104170,
        ];

        let mut buffer = new_test_buffer();
        let buffer_size = get_buffer_size_from_delay(K_COMMON_AVG_BITRATE, common_buffer_delay());
        buffer.set_parameters(
            buffer_size,
            K_COMMON_AVG_BITRATE,
            K_COMMON_PEAK_BITRATE,
            false,
        );
        assert_eq!(buffer_size, buffer.buffer_size());
        assert_eq!(K_COMMON_AVG_BITRATE, buffer.average_bitrate());

        let mut timestamp = TimeDelta::from_micros(0);
        for encoded_size in K_FRAME_SEQUENCE_VALUES {
            buffer.add_frame_bytes(encoded_size, timestamp);
            timestamp += TimeDelta::from_micros(K_MICROSECONDS_PER_SECOND / K_COMMON_FPS);
        }

        buffer.set_parameters(
            buffer_size / 2,
            K_COMMON_AVG_BITRATE,
            K_COMMON_PEAK_BITRATE,
            true,
        );
        // The size of the buffer remains the same, since it will be reduced
        // gradually.
        assert_eq!(buffer_size, buffer.buffer_size());
        assert_eq!(K_COMMON_AVG_BITRATE, buffer.average_bitrate());

        for (frame_index, encoded_size) in K_FRAME_SEQUENCE_VALUES.into_iter().enumerate() {
            buffer.shrink(timestamp);
            buffer.add_frame_bytes(encoded_size, timestamp);
            assert_eq!(K_BUFFER_SHRINKING_VALUES[frame_index], buffer.buffer_size());
            timestamp += TimeDelta::from_micros(K_MICROSECONDS_PER_SECOND / K_COMMON_FPS);
        }

        // The size of the buffer changes immediately, since the peak bitrate is
        // less than 1.5 of the average bitrate.
        buffer.set_parameters(
            buffer_size / 3,
            K_COMMON_AVG_BITRATE,
            (K_COMMON_AVG_BITRATE as f32 * 1.2f32) as u32,
            true,
        );
        assert_eq!(buffer_size / 3, buffer.buffer_size());
        assert_eq!(K_COMMON_AVG_BITRATE, buffer.average_bitrate());
    }

    // Checks the buffer overshoot condition. After running the test frame
    // sequence the buffer should overshoot at the predefined frame index.
    #[test]
    fn check_buffer_overshoot() {
        const K_FRAME_SEQUENCE_VALUES: [usize; 10] = [
            30000, 10000, 10000, 10000, 10000, 10000, 10000, 10000, 10000, 10000,
        ];
        const K_EXPECTED_FRAME_OVERSHOOTING_INDEX: usize = 6;

        let mut buffer = new_test_buffer();
        let buffer_size = get_buffer_size_from_delay(
            K_COMMON_AVG_BITRATE,
            TimeDelta::from_micros(common_buffer_delay().in_micros() / 2),
        );
        buffer.set_parameters(
            buffer_size,
            K_COMMON_AVG_BITRATE,
            K_COMMON_PEAK_BITRATE,
            false,
        );
        assert_eq!(buffer_size, buffer.buffer_size());
        assert_eq!(K_COMMON_AVG_BITRATE, buffer.average_bitrate());

        let mut timestamp = TimeDelta::from_micros(0);
        for (frame_index, encoded_size) in K_FRAME_SEQUENCE_VALUES.into_iter().enumerate() {
            buffer.add_frame_bytes(encoded_size, timestamp);
            if !buffer.frame_overshooting() {
                assert!(K_EXPECTED_FRAME_OVERSHOOTING_INDEX > frame_index);
            } else {
                assert!(K_EXPECTED_FRAME_OVERSHOOTING_INDEX <= frame_index);
            }
            timestamp += TimeDelta::from_micros(K_MICROSECONDS_PER_SECOND / K_COMMON_FPS);
        }
    }

    // Checks the buffer fullness cap used for desktop sources. A large frame
    // drives the buffer above the cap. It must clamp the buffered bytes to
    // kMaxBufferFullness (1.5x) of the buffer size.
    #[test]
    fn check_desktop_buffer_fullness_cap() {
        let buffer_size = get_buffer_size_from_delay(K_COMMON_AVG_BITRATE, common_buffer_delay());
        let large_frame_bytes = 2 * buffer_size;
        let expected_capped_bytes = (buffer_size * 3 / 2) as i32;
        let timestamp = TimeDelta::from_micros(0);

        // The buffer fullness is capped.
        let mut capped_buffer = HRDBuffer::new(buffer_size, K_COMMON_AVG_BITRATE, true);
        capped_buffer.add_frame_bytes(large_frame_bytes, timestamp);
        assert!(capped_buffer.frame_overshooting());
        assert_eq!(
            expected_capped_bytes,
            capped_buffer.last_frame_buffer_bytes()
        );
    }
}
