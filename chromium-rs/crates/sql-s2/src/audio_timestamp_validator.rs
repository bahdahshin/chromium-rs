// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/audio_timestamp_validator.{h,cc}`.
//!
//! The C++ `std::unique_ptr<MediaLog>` is an `Option<MediaLog>` here. It is
//! empty when the caller passed no log, as `MediaLog::CloneSafely` gives.

use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s3::audio_buffer::AudioBuffer;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::audio_timestamp_helper::AudioTimestampHelper;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s6::media_log::MediaLog;
use media_base_s6::{limited_media_log, media_log};

/// `kGapWarningThresholdMsec`.
const GAP_WARNING_THRESHOLD_MSEC: u32 = 50;
/// `kLimitTriesForStableTiming`.
const LIMIT_TRIES_FOR_STABLE_TIMING: i32 = 5;
/// `kStableTimeGapThrsholdMsec`.
const STABLE_TIME_GAP_THRESHOLD_MSEC: i64 = 1;
/// `kMaxTimestampGapWarnings`.
const MAX_TIMESTAMP_GAP_WARNINGS: i32 = 10;

/// `|ms|` for a `TimeDelta` in milliseconds. The C++ `std::abs` of
/// `int64_t`; the minimum is saturated here instead of overflowing.
fn abs_millis(delta: TimeDelta) -> i64 {
    delta.in_millis().saturating_abs()
}

/// `media::AudioTimestampValidator`.
pub struct AudioTimestampValidator {
    /// `has_codec_delay_`.
    has_codec_delay: bool,
    /// `media_log_`.
    media_log: Option<MediaLog>,
    /// `audio_output_ts_helper_`: made when the first output is recorded.
    audio_output_ts_helper: Option<AudioTimestampHelper>,
    /// `audio_base_ts_`.
    audio_base_ts: TimeDelta,
    /// `reached_stable_state_`.
    reached_stable_state: bool,
    /// `num_unstable_audio_tries_`.
    num_unstable_audio_tries: i32,
    /// `limit_unstable_audio_tries_`.
    limit_unstable_audio_tries: i32,
    /// `drift_warning_threshold_msec_`: a `uint32_t` in C++.
    drift_warning_threshold_msec: u32,
    /// `num_timestamp_gap_warnings_`.
    num_timestamp_gap_warnings: i32,
}

impl AudioTimestampValidator {
    /// `AudioTimestampValidator(decoder_config, media_log)`.
    pub fn new(decoder_config: &AudioDecoderConfig, media_log: Option<&MediaLog>) -> Self {
        debug_assert!(decoder_config.is_valid_config());
        Self {
            has_codec_delay: decoder_config.codec_delay() > 0,
            media_log: MediaLog::clone_safely(media_log),
            audio_output_ts_helper: None,
            audio_base_ts: NO_TIMESTAMP,
            reached_stable_state: false,
            num_unstable_audio_tries: 0,
            limit_unstable_audio_tries: LIMIT_TRIES_FOR_STABLE_TIMING,
            drift_warning_threshold_msec: GAP_WARNING_THRESHOLD_MSEC,
            num_timestamp_gap_warnings: 0,
        }
    }

    /// `CheckForTimestampGap`: compares the timestamp of an encoded buffer with
    /// the timestamp of the output so far, and warns about a gap.
    pub fn check_for_timestamp_gap(&mut self, buffer: &DecoderBuffer) {
        if buffer.end_of_stream() {
            return;
        }

        debug_assert_ne!(NO_TIMESTAMP, buffer.timestamp());

        let discard_padding = buffer.discard_padding();
        let has_no_padding = match discard_padding {
            None => true,
            Some((front, back)) => front == TimeDelta::ZERO && back == TimeDelta::ZERO,
        };
        if self.audio_base_ts == NO_TIMESTAMP && !self.has_codec_delay && has_no_padding {
            // The stream has neither codec delay nor discard padding, so the
            // timestamps should be stable from the start.
            self.limit_unstable_audio_tries = 0;
        }

        if self.num_unstable_audio_tries > self.limit_unstable_audio_tries {
            return;
        }

        let Some(helper) = self.audio_output_ts_helper.as_mut() else {
            self.audio_base_ts = buffer.timestamp();
            return;
        };

        debug_assert!(helper.base_timestamp().is_some());
        let expected_ts = helper.get_timestamp();
        let ts_delta = buffer.timestamp() - expected_ts;

        if !self.reached_stable_state {
            if abs_millis(ts_delta) < STABLE_TIME_GAP_THRESHOLD_MSEC {
                self.reached_stable_state = true;
            } else {
                let orig_offset = helper.base_timestamp().unwrap_or_default();
                let decoded_frame_count = helper.frame_count();
                helper.set_base_timestamp(orig_offset + ts_delta);
                // C++ passes the `int64_t` as an `int`, which wraps.
                helper.add_frames(decoded_frame_count as i32);

                self.num_unstable_audio_tries += 1;
                if self.num_unstable_audio_tries > self.limit_unstable_audio_tries {
                    if let Some(log) = self.media_log.as_ref() {
                        media_log!(
                            Warning,
                            log,
                            "Failed to reconcile encoded audio times with decoded output."
                        );
                    }
                }
            }
            return;
        }

        let gap_ms = abs_millis(ts_delta);
        if gap_ms > i64::from(self.drift_warning_threshold_msec) {
            let time_us = buffer.timestamp().in_micros();
            let expected_us = expected_ts.in_micros();
            let delta_us = ts_delta.in_micros();
            match self.media_log.as_ref() {
                Some(log) => limited_media_log!(
                    Warning,
                    log,
                    self.num_timestamp_gap_warnings,
                    MAX_TIMESTAMP_GAP_WARNINGS,
                    " Large timestamp gap detected; may cause AV sync to drift. time:{time_us}us expected:{expected_us}us delta:{delta_us}us"
                ),
                None => {
                    if self.num_timestamp_gap_warnings < MAX_TIMESTAMP_GAP_WARNINGS {
                        self.num_timestamp_gap_warnings += 1;
                    }
                }
            }
            // C++ assigns the `int64_t` to a `uint32_t`, which wraps.
            self.drift_warning_threshold_msec = gap_ms as u32;
        }
    }

    /// `RecordOutputDuration`: counts the frames of a decoded buffer.
    pub fn record_output_duration(&mut self, audio_buffer: &AudioBuffer) {
        if self.audio_output_ts_helper.is_none() {
            debug_assert_ne!(self.audio_base_ts, NO_TIMESTAMP);
            let mut helper = AudioTimestampHelper::new(audio_buffer.sample_rate());
            helper.set_base_timestamp(self.audio_base_ts);
            self.audio_output_ts_helper = Some(helper);
        }

        if let Some(helper) = self.audio_output_ts_helper.as_mut() {
            helper.add_frames(audio_buffer.frame_count());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use media_base_s1::channel_layout::ChannelLayoutConfig;
    use media_base_s1::sample_format::SampleFormat;
    use media_base_s2::audio_codecs::AudioCodec;
    use media_base_s2::encryption_scheme::EncryptionScheme;
    use media_base_s3::audio_buffer::AudioBufferSpec;
    use media_base_s4::media_log_record::MediaLogRecord;
    use media_base_s6::media_log::MediaLogBackend;
    use media_base_s6::media_util::empty_extra_data;

    const SAMPLES_PER_SECOND: i32 = 10000;
    const CHANNEL_COUNT: i32 = 2;
    /// `kFramesPerBuffer`: 20 ms at 10000 samples per second.
    const FRAMES_PER_BUFFER: i32 = 200;

    fn buffer_duration() -> TimeDelta {
        TimeDelta::from_millis(20)
    }

    /// Collects the messages that a media log receives, as the strict mock does.
    #[derive(Clone, Default)]
    struct Messages(Arc<Mutex<Vec<String>>>);

    impl Messages {
        fn count_containing(&self, text: &str) -> usize {
            self.0
                .lock()
                .map(|messages| messages.iter().filter(|m| m.contains(text)).count())
                .unwrap_or(0)
        }
        fn total(&self) -> usize {
            self.0.lock().map(|messages| messages.len()).unwrap_or(0)
        }
    }

    struct Backend(Messages);

    impl MediaLogBackend for Backend {
        fn add_log_record_locked(&mut self, record: MediaLogRecord) {
            if let Some(chromium_base::value::Value::String(text)) = record.params.get("warning") {
                if let Ok(mut messages) = (self.0).0.lock() {
                    messages.push(text.clone());
                }
            }
        }
    }

    fn make_log() -> (MediaLog, Messages) {
        let messages = Messages::default();
        let log = MediaLog::with_backend(Box::new(Backend(messages.clone())));
        (log, messages)
    }

    fn make_config(codec_delay: i32) -> AudioDecoderConfig {
        let mut config = AudioDecoderConfig::default();
        config.initialize(
            AudioCodec::Vorbis,
            SampleFormat::PlanarF32,
            ChannelLayoutConfig::stereo(),
            SAMPLES_PER_SECOND,
            &empty_extra_data(),
            EncryptionScheme::Unencrypted,
            TimeDelta::ZERO,
            codec_delay,
        );
        config
    }

    /// `MakeAudioBuffer<float>` with the properties that the validator reads:
    /// the sample rate and the frame count.
    fn make_audio_buffer() -> AudioBuffer {
        AudioBuffer::create_buffer(
            AudioBufferSpec {
                sample_format: SampleFormat::PlanarF32,
                channel_layout: media_base_s1::channel_layout::ChannelLayout::Stereo,
                channel_count: CHANNEL_COUNT,
                sample_rate: SAMPLES_PER_SECOND,
                frame_count: FRAMES_PER_BUFFER,
            },
            None,
        )
    }

    fn encoded_buffer(
        timestamp: TimeDelta,
        discard_padding: Option<(TimeDelta, TimeDelta)>,
    ) -> DecoderBuffer {
        let mut buffer = DecoderBuffer::new(0);
        buffer.set_timestamp(timestamp);
        if let Some(padding) = discard_padding {
            buffer.set_discard_padding(padding);
        }
        buffer
    }

    /// The parameters of the C++ test: output delay, codec delay and front
    /// discard.
    fn parameter_sets() -> Vec<(i32, i32, TimeDelta)> {
        let mut sets = Vec::new();
        for output_delay in [0, 10] {
            for codec_delay in [0, 512] {
                for front_discard in [TimeDelta::ZERO, TimeDelta::from_millis(65)] {
                    sets.push((output_delay, codec_delay, front_discard));
                }
            }
        }
        sets
    }

    #[test]
    fn warn_for_erratic_times() {
        for (output_delay, codec_delay, front_discard) in parameter_sets() {
            let config = make_config(codec_delay);
            let (log, messages) = make_log();
            let mut validator = AudioTimestampValidator::new(&config, Some(&log));
            let random_offsets = [TimeDelta::from_millis(100), TimeDelta::from_millis(350)];
            for i in 0..100 {
                let offset = random_offsets[i % random_offsets.len()];
                let timestamp = buffer_duration().mul(i as i64) + offset;
                let padding = (i == 0).then_some((front_discard, TimeDelta::ZERO));
                let buffer = encoded_buffer(timestamp, padding);
                validator.check_for_timestamp_gap(&buffer);
                if i as i32 >= output_delay {
                    let decoded = make_audio_buffer();
                    validator.record_output_duration(&decoded);
                }
            }
            assert_eq!(
                messages.count_containing(
                    "Failed to reconcile encoded audio times with decoded output."
                ),
                1
            );
            assert_eq!(messages.count_containing("timestamp gap detected"), 0);
            assert_eq!(messages.total(), 1);
        }
    }

    #[test]
    fn no_warning_for_valid_times() {
        for (output_delay, codec_delay, front_discard) in parameter_sets() {
            let config = make_config(codec_delay);
            let (log, messages) = make_log();
            let mut validator = AudioTimestampValidator::new(&config, Some(&log));
            for i in 0..100 {
                let timestamp = buffer_duration().mul(i as i64);
                let padding = (i == 0).then_some((front_discard, TimeDelta::ZERO));
                let buffer = encoded_buffer(timestamp, padding);
                validator.check_for_timestamp_gap(&buffer);
                if i >= output_delay {
                    let decoded = make_audio_buffer();
                    validator.record_output_duration(&decoded);
                }
            }
            assert_eq!(messages.total(), 0);
        }
    }

    #[test]
    fn single_warn_for_single_large_gap() {
        for (output_delay, codec_delay, front_discard) in parameter_sets() {
            let config = make_config(codec_delay);
            let (log, messages) = make_log();
            let mut validator = AudioTimestampValidator::new(&config, Some(&log));
            for i in 0..100 {
                let offset = if i >= 50 {
                    TimeDelta::from_millis(100)
                } else {
                    TimeDelta::ZERO
                };
                let timestamp = buffer_duration().mul(i as i64) + offset;
                let padding = (i == 0).then_some((front_discard, TimeDelta::ZERO));
                let buffer = encoded_buffer(timestamp, padding);
                validator.check_for_timestamp_gap(&buffer);
                if i >= output_delay {
                    let decoded = make_audio_buffer();
                    validator.record_output_duration(&decoded);
                }
            }
            assert_eq!(messages.count_containing("timestamp gap detected"), 1);
            assert_eq!(
                messages.count_containing(
                    "Failed to reconcile encoded audio times with decoded output."
                ),
                0
            );
            assert_eq!(messages.total(), 1);
        }
    }

    #[test]
    fn repeated_warn_for_slow_accumulating_drift() {
        for (output_delay, codec_delay, _front_discard) in parameter_sets() {
            let config = make_config(codec_delay);
            let (log, messages) = make_log();
            let mut validator = AudioTimestampValidator::new(&config, Some(&log));
            // The C++ test counts the warnings it expects, up to the limit.
            const MAX_TIMESTAMP_GAP_WARNINGS_IN_TEST: i32 = 10;
            let mut expected_warnings = 0;
            for i in 0..100 {
                let offset = if i >= output_delay + 2 {
                    TimeDelta::from_millis(1).mul(i as i64)
                } else {
                    TimeDelta::ZERO
                };
                let timestamp = buffer_duration().mul(i as i64) + offset;
                if offset > TimeDelta::from_millis(50)
                    && expected_warnings < MAX_TIMESTAMP_GAP_WARNINGS_IN_TEST
                {
                    expected_warnings += 1;
                }
                let buffer = encoded_buffer(timestamp, None);
                validator.check_for_timestamp_gap(&buffer);
                if i >= output_delay {
                    let decoded = make_audio_buffer();
                    validator.record_output_duration(&decoded);
                }
            }
            assert_eq!(
                messages.count_containing("timestamp gap detected"),
                expected_warnings as usize
            );
            assert_eq!(
                messages.count_containing(
                    "Failed to reconcile encoded audio times with decoded output."
                ),
                0
            );
        }
    }
}
