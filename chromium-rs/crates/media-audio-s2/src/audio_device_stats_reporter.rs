// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/audio_device_stats_reporter.h` and `.cc`.
//!
//! The C++ code records to the global UMA histograms. Here the samples go to
//! a `chromium_base::metrics::Histograms` that the caller passes in. Each
//! sample is recorded under the name that the C++ histogram has. The bucket
//! limits of the C++ calls do not change which samples are recorded, so they
//! are not passed.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use media_base_s1::audio_glitch_info::AudioGlitchInfo;
use media_base_s1::audio_latency::{AudioLatency, AudioLatencyType};
use media_base_s1::audio_parameters::AudioParameters;

/// Whether the stats are for a stream that is output or input. The C++
/// `AudioDeviceStatsReporter::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Input,
    Output,
}

/// What a period of samples is aggregated over. The C++ `SamplingPeriod`.
/// `Short` is an entire stream of less than 1000 callbacks, and `Intervals`
/// is exactly 1000 callbacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SamplingPeriod {
    Short,
    Intervals,
}

#[derive(Clone, Copy, Debug, Default)]
struct Stats {
    callback_count: i32,
    glitch_count: i32,
    glitch_duration: TimeDelta,
}

/// The histograms that receive one aggregated value. Output streams write to
/// two names: the plain one, and the one with the latency tag.
#[derive(Clone, Debug, Default)]
struct AggregateNames {
    short: Vec<String>,
    intervals: Vec<String>,
}

/// Uploads audio UMA stats at the AudioOutputDevice/AudioInputDevice level.
/// Uploads Short stats on destruction, for streams shorter than 1000 callbacks.
/// For streams of at least 1000 callbacks it uploads Interval stats every 1000
/// callbacks and drops any unuploaded stats on destruction.
#[derive(Debug)]
pub struct AudioDeviceStatsReporter {
    stats: Stats,
    /// The duration that a single callback covers.
    callback_duration: TimeDelta,
    histograms: Histograms,
    /// The names for the delay, recorded on every callback.
    delay_names: Vec<String>,
    glitch_count_names: AggregateNames,
    glitch_duration_names: AggregateNames,
    /// Whether the stream is shorter than 1000 callbacks.
    stream_is_short: bool,
    /// Whether or not we have received and discarded the data from the first
    /// callback. For input, this is always true, as the first callback should
    /// not be discarded.
    discarded_first_callback: bool,
}

/// The number of callbacks that make up one interval.
const INTERVAL_CALLBACK_COUNT: i32 = 1000;

impl AudioDeviceStatsReporter {
    /// Creates a reporter for a stream with `params`, which records into
    /// `histograms`. Panics when `params` is not valid, as the C++ `CHECK`.
    pub fn new(params: &AudioParameters, type_: Type, histograms: Histograms) -> Self {
        assert!(params.is_valid(), "CHECK(params.IsValid())");
        let latency = params.latency_tag();
        Self {
            stats: Stats::default(),
            callback_duration: params.get_buffer_duration(),
            histograms,
            delay_names: realtime_names("Delay", latency, type_),
            glitch_count_names: aggregate_names("GlitchCount", latency, type_),
            glitch_duration_names: aggregate_names("GlitchDuration", latency, type_),
            stream_is_short: true,
            // For output, the first callback is discarded. Not for input.
            discarded_first_callback: type_ != Type::Output,
        }
    }

    /// In the case when type is kOutput, this is called by AudioOutputDevice
    /// every time it pulls more data using AudioRendererSink::RenderCallback::
    /// Render(). In the case of kInput, it is called by AudioInputDevice every
    /// time it pushes data using AudioCapturerSource::CaptureCallback::
    /// Capture(). Uploads Interval stats every 1000 callbacks.
    pub fn report_callback(&mut self, delay: TimeDelta, glitch_info: &AudioGlitchInfo) {
        // In the case of output streams, when the stream is started, the first
        // callback always contains a delay of 0 and empty glitch info. This
        // should not be included in the stats. See sync_reader.cc.
        if !self.discarded_first_callback {
            self.discarded_first_callback = true;
            return;
        }

        for name in &self.delay_names {
            self.histograms.record(name, delay.in_millis());
        }

        self.stats.callback_count += 1;
        self.stats.glitch_count = self
            .stats
            .glitch_count
            .wrapping_add(glitch_info.count as i32);
        self.stats.glitch_duration += glitch_info.duration;

        if self.stats.callback_count >= INTERVAL_CALLBACK_COUNT {
            self.upload_stats(self.stats, SamplingPeriod::Intervals);
            self.stats = Stats::default();
            self.stream_is_short = false;
        }
    }

    fn upload_stats(&self, stats: Stats, sampling_period: SamplingPeriod) {
        let stats_duration = self.callback_duration.mul(i64::from(stats.callback_count));
        debug_assert!(stats_duration.in_micros() > 0);
        // std::round of 1000 * glitch_duration / stats_duration.
        let glitch_duration_permille = (stats.glitch_duration.mul(1000).in_micros() as f64
            / stats_duration.in_micros() as f64)
            .round() as i64;

        self.record_aggregate(
            &self.glitch_count_names,
            i64::from(stats.glitch_count),
            sampling_period,
        );
        self.record_aggregate(
            &self.glitch_duration_names,
            glitch_duration_permille,
            sampling_period,
        );
    }

    fn record_aggregate(
        &self,
        names: &AggregateNames,
        value: i64,
        sampling_period: SamplingPeriod,
    ) {
        let names = match sampling_period {
            SamplingPeriod::Short => &names.short,
            SamplingPeriod::Intervals => &names.intervals,
        };
        for name in names {
            self.histograms.record(name, value);
        }
    }
}

impl Drop for AudioDeviceStatsReporter {
    fn drop(&mut self) {
        if self.stream_is_short && self.stats.callback_count > 0 {
            self.upload_stats(self.stats, SamplingPeriod::Short);
        }
    }
}

/// The C++ prefix of the histogram names for `type_`.
fn base_name(type_: Type, stat_name: &str) -> String {
    let prefix = match type_ {
        Type::Output => "Media.AudioOutputDevice.AudioService",
        Type::Input => "Media.AudioInputDevice.AudioService",
    };
    format!("{prefix}{stat_name}")
}

/// Names for the histograms of `CreateAggregateCallback`. Input ignores the
/// latency, and records only the plain names.
///
/// Media.AudioOutputDevice.AudioServiceGlitchCount.*.*
/// Media.AudioOutputDevice.AudioServiceDroppedAudio.*.*
/// Media.AudioInputDevice.AudioServiceGlitchCount.*
/// Media.AudioInputDevice.AudioServiceDroppedAudio.*
fn aggregate_names(stat_name: &str, latency: AudioLatencyType, type_: Type) -> AggregateNames {
    let base = base_name(type_, stat_name);
    let short = format!("{base}.Short");
    let intervals = format!("{base}.Intervals");
    if type_ == Type::Input {
        return AggregateNames {
            short: vec![short],
            intervals: vec![intervals],
        };
    }
    let latency_tag = AudioLatency::type_to_string(latency);
    AggregateNames {
        short: vec![short.clone(), format!("{short}.{latency_tag}")],
        intervals: vec![intervals.clone(), format!("{intervals}.{latency_tag}")],
    }
}

/// Names for the histograms of `CreateRealtimeCallback`:
/// Media.AudioOutputDevice.AudioServiceDelay.*
/// Media.AudioInputDevice.AudioServiceDelay.*
/// Input ignores the latency, and records only the plain name.
fn realtime_names(stat_name: &str, latency: AudioLatencyType, type_: Type) -> Vec<String> {
    let base = base_name(type_, stat_name);
    if type_ == Type::Input {
        return vec![base];
    }
    let latency_tag = AudioLatency::type_to_string(latency);
    vec![base.clone(), format!("{base}.{latency_tag}")]
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_base_s1::audio_parameters::Format;
    use media_base_s1::channel_layout::ChannelLayoutConfig;

    const RENDER_DELAY: &str = "Media.AudioOutputDevice.AudioServiceDelay";
    const RENDER_GLITCH_COUNT_SHORT: &str = "Media.AudioOutputDevice.AudioServiceGlitchCount.Short";
    const RENDER_GLITCH_COUNT_INTERVALS: &str =
        "Media.AudioOutputDevice.AudioServiceGlitchCount.Intervals";
    const RENDER_GLITCH_DURATION_SHORT: &str =
        "Media.AudioOutputDevice.AudioServiceGlitchDuration.Short";
    const RENDER_GLITCH_DURATION_INTERVALS: &str =
        "Media.AudioOutputDevice.AudioServiceGlitchDuration.Intervals";
    const CAPTURE_DELAY: &str = "Media.AudioInputDevice.AudioServiceDelay";
    const CAPTURE_GLITCH_COUNT_SHORT: &str = "Media.AudioInputDevice.AudioServiceGlitchCount.Short";
    const CAPTURE_GLITCH_COUNT_INTERVALS: &str =
        "Media.AudioInputDevice.AudioServiceGlitchCount.Intervals";
    const CAPTURE_GLITCH_DURATION_SHORT: &str =
        "Media.AudioInputDevice.AudioServiceGlitchDuration.Short";
    const CAPTURE_GLITCH_DURATION_INTERVALS: &str =
        "Media.AudioInputDevice.AudioServiceGlitchDuration.Intervals";

    fn stereo_params(latency: AudioLatencyType) -> AudioParameters {
        let mut params = AudioParameters::new(
            Format::PcmLowLatency,
            ChannelLayoutConfig::stereo(),
            48000,
            480,
        );
        params.set_latency_tag(latency);
        params
    }

    fn glitch(failed: bool, params: &AudioParameters) -> AudioGlitchInfo {
        AudioGlitchInfo {
            duration: if failed {
                params.get_buffer_duration()
            } else {
                TimeDelta::ZERO
            },
            count: u32::from(failed),
        }
    }

    fn run_short(histograms: &Histograms, params: &AudioParameters, type_: Type) {
        let mut reporter = AudioDeviceStatsReporter::new(params, type_, histograms.clone());
        // The first callback should be ignored for output in the stats.
        reporter.report_callback(
            TimeDelta::ZERO,
            &AudioGlitchInfo {
                duration: TimeDelta::ZERO,
                count: 0,
            },
        );
        for i in 0..100 {
            let delay = TimeDelta::from_millis(if i % 2 == 1 { 60 } else { 140 });
            reporter.report_callback(delay, &glitch(i % 2 == 1, params));
        }
    }

    /// The latency types of the C++ test instantiation, with the tags that
    /// the C++ test expects.
    const LATENCY_TAGS: [(AudioLatencyType, &str); 5] = [
        (AudioLatencyType::ExactMs, ".LatencyExactMs"),
        (AudioLatencyType::Interactive, ".LatencyInteractive"),
        (AudioLatencyType::Rtc, ".LatencyRtc"),
        (AudioLatencyType::Playback, ".LatencyPlayback"),
        (AudioLatencyType::Unknown, ".LatencyUnknown"),
    ];

    #[test]
    fn output_short_stream() {
        // The same test for every latency type that the C++ test has.
        for (latency, tag) in LATENCY_TAGS {
            let params = stereo_params(latency);
            let histograms = Histograms::default();
            run_short(&histograms, &params, Type::Output);

            // 50 callbacks at 60 ms and 50 at 140 ms, with and without the tag.
            assert_eq!(histograms.count(RENDER_DELAY, 60), 50);
            assert_eq!(histograms.count(&format!("{RENDER_DELAY}{tag}"), 60), 50);
            assert_eq!(histograms.count(RENDER_DELAY, 140), 50);
            assert_eq!(histograms.count(&format!("{RENDER_DELAY}{tag}"), 140), 50);
            assert_eq!(histograms.count(RENDER_GLITCH_COUNT_SHORT, 50), 1);
            assert_eq!(
                histograms.count(&format!("{RENDER_GLITCH_COUNT_SHORT}{tag}"), 50),
                1
            );
            assert_eq!(histograms.count(RENDER_GLITCH_DURATION_SHORT, 500), 1);
            assert_eq!(
                histograms.count(&format!("{RENDER_GLITCH_DURATION_SHORT}{tag}"), 500),
                1
            );
            assert_eq!(histograms.total(RENDER_GLITCH_COUNT_INTERVALS), 0);
            assert_eq!(histograms.total(RENDER_GLITCH_DURATION_INTERVALS), 0);
        }
    }

    #[test]
    fn output_long_stream() {
        // The same test for every latency type that the C++ test has.
        for (latency, tag) in LATENCY_TAGS {
            let params = stereo_params(latency);
            let histograms = Histograms::default();
            let mut reporter =
                AudioDeviceStatsReporter::new(&params, Type::Output, histograms.clone());

            // The first callback should be ignored in the stats.
            reporter.report_callback(
                TimeDelta::ZERO,
                &AudioGlitchInfo {
                    duration: TimeDelta::ZERO,
                    count: 0,
                },
            );

            // A complete interval where half the callbacks are glitchy.
            for i in 0..1000 {
                let delay = TimeDelta::from_millis(if i % 2 == 1 { 60 } else { 140 });
                reporter.report_callback(delay, &glitch(i % 2 == 1, &params));
            }
            // A complete interval where a quarter of the callbacks are glitchy.
            for i in 0..1000 {
                let delay = TimeDelta::from_millis(if i % 2 == 1 { 10 } else { 190 });
                reporter.report_callback(delay, &glitch(i % 4 == 0, &params));
            }
            // Half an interval, which will not be reflected in the interval
            // logs, but will be reflected in the delay logs.
            for i in 0..500 {
                reporter.report_callback(TimeDelta::from_millis(100), &glitch(i % 3 == 0, &params));
            }

            let tagged = |name: &str| format!("{name}{tag}");

            // Data from the first interval.
            assert_eq!(histograms.count(RENDER_DELAY, 60), 500);
            assert_eq!(histograms.count(&tagged(RENDER_DELAY), 60), 500);
            assert_eq!(histograms.count(RENDER_DELAY, 140), 500);
            assert_eq!(histograms.count(&tagged(RENDER_DELAY), 140), 500);
            assert_eq!(histograms.count(RENDER_GLITCH_COUNT_INTERVALS, 500), 1);
            assert_eq!(
                histograms.count(&tagged(RENDER_GLITCH_COUNT_INTERVALS), 500),
                1
            );
            assert_eq!(histograms.count(RENDER_GLITCH_DURATION_INTERVALS, 500), 1);
            assert_eq!(
                histograms.count(&tagged(RENDER_GLITCH_DURATION_INTERVALS), 500),
                1
            );

            // Data from the second interval.
            assert_eq!(histograms.count(RENDER_DELAY, 10), 500);
            assert_eq!(histograms.count(&tagged(RENDER_DELAY), 10), 500);
            assert_eq!(histograms.count(RENDER_DELAY, 190), 500);
            assert_eq!(histograms.count(&tagged(RENDER_DELAY), 190), 500);
            assert_eq!(histograms.count(RENDER_GLITCH_COUNT_INTERVALS, 250), 1);
            assert_eq!(
                histograms.count(&tagged(RENDER_GLITCH_COUNT_INTERVALS), 250),
                1
            );
            assert_eq!(histograms.count(RENDER_GLITCH_DURATION_INTERVALS, 250), 1);
            assert_eq!(
                histograms.count(&tagged(RENDER_GLITCH_DURATION_INTERVALS), 250),
                1
            );

            // Data from the last, incomplete interval.
            assert_eq!(histograms.count(RENDER_DELAY, 100), 500);
            assert_eq!(histograms.count(&tagged(RENDER_DELAY), 100), 500);

            drop(reporter);
            assert_eq!(histograms.total(RENDER_GLITCH_COUNT_SHORT), 0);
            assert_eq!(histograms.total(RENDER_GLITCH_DURATION_SHORT), 0);
        }
    }

    #[test]
    fn input_short_stream() {
        let params = stereo_params(AudioLatencyType::Interactive);
        let histograms = Histograms::default();
        let mut reporter = AudioDeviceStatsReporter::new(&params, Type::Input, histograms.clone());
        for i in 0..100 {
            let delay = TimeDelta::from_millis(if i % 2 == 1 { 60 } else { 140 });
            reporter.report_callback(delay, &glitch(i % 2 == 1, &params));
        }
        drop(reporter);

        assert_eq!(histograms.count(CAPTURE_DELAY, 60), 50);
        assert_eq!(histograms.count(CAPTURE_DELAY, 140), 50);
        assert_eq!(histograms.count(CAPTURE_GLITCH_COUNT_SHORT, 50), 1);
        assert_eq!(histograms.count(CAPTURE_GLITCH_DURATION_SHORT, 500), 1);
        assert_eq!(histograms.total(CAPTURE_GLITCH_COUNT_INTERVALS), 0);
        assert_eq!(histograms.total(CAPTURE_GLITCH_DURATION_INTERVALS), 0);
    }

    #[test]
    fn input_long_stream() {
        let params = stereo_params(AudioLatencyType::Interactive);
        let histograms = Histograms::default();
        let mut reporter = AudioDeviceStatsReporter::new(&params, Type::Input, histograms.clone());
        for i in 0..1000 {
            let delay = TimeDelta::from_millis(if i % 2 == 1 { 60 } else { 140 });
            reporter.report_callback(delay, &glitch(i % 2 == 1, &params));
        }
        for i in 0..1000 {
            let delay = TimeDelta::from_millis(if i % 2 == 1 { 10 } else { 190 });
            reporter.report_callback(delay, &glitch(i % 4 == 0, &params));
        }
        for i in 0..500 {
            reporter.report_callback(TimeDelta::from_millis(100), &glitch(i % 3 == 0, &params));
        }

        assert_eq!(histograms.count(CAPTURE_DELAY, 60), 500);
        assert_eq!(histograms.count(CAPTURE_DELAY, 140), 500);
        assert_eq!(histograms.count(CAPTURE_GLITCH_COUNT_INTERVALS, 500), 1);
        assert_eq!(histograms.count(CAPTURE_GLITCH_DURATION_INTERVALS, 500), 1);
        assert_eq!(histograms.count(CAPTURE_DELAY, 10), 500);
        assert_eq!(histograms.count(CAPTURE_DELAY, 190), 500);
        assert_eq!(histograms.count(CAPTURE_GLITCH_COUNT_INTERVALS, 250), 1);
        assert_eq!(histograms.count(CAPTURE_GLITCH_DURATION_INTERVALS, 250), 1);
        assert_eq!(histograms.count(CAPTURE_DELAY, 100), 500);
        drop(reporter);
        assert_eq!(histograms.total(CAPTURE_GLITCH_COUNT_SHORT), 0);
        assert_eq!(histograms.total(CAPTURE_GLITCH_DURATION_SHORT), 0);
    }
}
