// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/amplitude_peak_detector.{h,cc}`.
//!
//! The C++ class runs its callback when the audio gets loud, for tracing. Its
//! category check, `TRACE_EVENT_CATEGORY_GROUP_ENABLED`, needs the tracing
//! system, which is not in any crate. Tracing is therefore off at construction,
//! and only [`AmplitudePeakDetector::set_is_tracing_enabled_for_tests`] turns it
//! on. While it is off, no sample is looked at, as in C++.
//!
//! The interleaved data is read from native-endian bytes, as the C++ reads the
//! memory. The lock of the C++ is a `Mutex`, which is held while the callback
//! runs, as the C++ `AutoLock` is.

use std::sync::{Mutex, MutexGuard, PoisonError};

use media_base_s1::audio_bus::AudioBus;
use media_base_s1::sample_format::{sample_format_to_bytes_per_channel, SampleFormat};
use media_base_s12::audio_sample_types::{FixedSampleTypeTraits, SampleTypeTraits};

/// Corresponds to approximately -6dbs.
const LOUDNESS_THRESHOLD: f32 = 0.5;

/// `PeakDetectedCB`: the callback that runs when a peak starts.
pub type PeakDetectedCb = Box<dyn Fn() + Send>;

/// `media::AmplitudePeakDetector`: runs a callback at the start of each loud
/// part of the audio, and not again until the audio has been quiet.
pub struct AmplitudePeakDetector {
    peak_detected_cb: PeakDetectedCb,
    /// `in_a_peak_`, guarded by the lock.
    in_a_peak: Mutex<bool>,
    /// `is_tracing_enabled_`.
    is_tracing_enabled: bool,
}

impl AmplitudePeakDetector {
    /// `AmplitudePeakDetector::AmplitudePeakDetector`.
    pub fn new(peak_detected_cb: PeakDetectedCb) -> Self {
        Self {
            peak_detected_cb,
            in_a_peak: Mutex::new(false),
            // The category check of the C++ is not ported (see the module docs).
            is_tracing_enabled: false,
        }
    }

    /// `AmplitudePeakDetector::SetIsTracingEnabledForTests`.
    pub fn set_is_tracing_enabled_for_tests(&mut self, is_tracing_enabled: bool) {
        self.is_tracing_enabled = is_tracing_enabled;
    }

    /// `AmplitudePeakDetector::FindPeak(base::span<const uint8_t>, SampleFormat)`.
    /// Looks for the start of a loud part in `data`, which holds samples of
    /// `sample_format` in native byte order.
    ///
    /// # Panics
    ///
    /// Panics if `data` does not hold whole samples, or if its start is not
    /// aligned to the sample size, as the C++ `CHECK`s do. Panics for a sample
    /// format without samples, as the C++ `NOTREACHED` does.
    pub fn find_peak(&self, data: &[u8], sample_format: SampleFormat) {
        if !self.is_tracing_enabled {
            return;
        }
        let bytes_per_sample =
            usize::try_from(sample_format_to_bytes_per_channel(sample_format)).unwrap_or_default();
        assert_eq!(0, data.len() % bytes_per_sample);
        assert_eq!(0, data.as_ptr() as usize % bytes_per_sample);
        match sample_format {
            SampleFormat::U8 => {
                let (min, max) = fixed_limits::<u8>();
                self.maybe_report_peak(is_data_loud(
                    data.iter().map(|&sample| f32::from(sample)),
                    f32::from(min),
                    f32::from(max),
                ));
            }
            SampleFormat::S16 => {
                let (min, max) = fixed_limits::<i16>();
                self.maybe_report_peak(is_data_loud(
                    data.chunks_exact(2)
                        .filter_map(|c| <[u8; 2]>::try_from(c).ok())
                        .map(|c| f32::from(i16::from_ne_bytes(c))),
                    f32::from(min),
                    f32::from(max),
                ));
            }
            SampleFormat::S32 => {
                let (min, max) = fixed_limits::<i32>();
                self.maybe_report_peak(is_data_loud(
                    data.chunks_exact(4)
                        .filter_map(|c| <[u8; 4]>::try_from(c).ok())
                        .map(|c| i32::from_ne_bytes(c) as f32),
                    min as f32,
                    max as f32,
                ));
            }
            SampleFormat::F32 => {
                self.maybe_report_peak(is_data_loud(
                    data.chunks_exact(4)
                        .filter_map(|c| <[u8; 4]>::try_from(c).ok())
                        .map(f32::from_ne_bytes),
                    -LOUDNESS_THRESHOLD,
                    LOUDNESS_THRESHOLD,
                ));
            }
            _ => panic!("FindPeak: unsupported sample format {sample_format:?}"),
        }
    }

    /// `AmplitudePeakDetector::FindPeak(const AudioBus*)`.
    pub fn find_peak_bus(&self, audio_bus: &AudioBus<'_>) {
        if !self.is_tracing_enabled {
            return;
        }
        self.maybe_report_peak(are_frames_loud(audio_bus));
    }

    /// `AmplitudePeakDetector::MaybeReportPeak`. Reports the start of a peak
    /// when the frames are loud and the last frames were not. The callback runs
    /// while the lock is held, as in C++.
    fn maybe_report_peak(&self, are_frames_loud: bool) {
        let mut in_a_peak: MutexGuard<'_, bool> = self
            .in_a_peak
            .lock()
            .unwrap_or_else(PoisonError::into_inner);

        // No change.
        if *in_a_peak == are_frames_loud {
            return;
        }

        *in_a_peak = are_frames_loud;

        // Volume has transitioned from quiet to loud; we found a rising edge.
        if *in_a_peak {
            (self.peak_detected_cb)();
        }
    }
}

/// `AreFramesLoud`: whether any channel of the bus has a loud sample.
fn are_frames_loud(audio_bus: &AudioBus<'_>) -> bool {
    debug_assert!(!audio_bus.is_bitstream_format());
    audio_bus.all_channels().into_iter().any(|channel| {
        is_data_loud(
            channel.iter().copied(),
            -LOUDNESS_THRESHOLD,
            LOUDNESS_THRESHOLD,
        )
    })
}

/// `IsDataLoud`: whether any sample is below `min_loudness` or above
/// `max_loudness`. The comparisons are made as `float`, as in C++.
fn is_data_loud(
    mut samples: impl Iterator<Item = f32>,
    min_loudness: f32,
    max_loudness: f32,
) -> bool {
    samples.any(|sample| sample < min_loudness || sample > max_loudness)
}

/// The loudness limits of a fixed-point sample type: the values of
/// `FixedSampleTypeTraits<T>::FromFloat(-kLoudnessThreshold)` and
/// `FromFloat(kLoudnessThreshold)`.
fn fixed_limits<T>() -> (T, T)
where
    FixedSampleTypeTraits<T>: SampleTypeTraits<ValueType = T>,
{
    (
        <FixedSampleTypeTraits<T> as SampleTypeTraits>::from_float(-LOUDNESS_THRESHOLD),
        <FixedSampleTypeTraits<T> as SampleTypeTraits>::from_float(LOUDNESS_THRESHOLD),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    /// `kLoudSample`.
    const LOUD_SAMPLE: f32 = 0.6;
    /// `kQuietSample`.
    const QUIET_SAMPLE: f32 = 0.4;
    /// `kChannels`.
    const CHANNELS: i32 = 2;
    /// `kFrames`.
    const FRAMES: usize = 240;
    /// `kSampleFormat`, used by the tests of raw samples.
    const SAMPLE_FORMAT: SampleFormat = SampleFormat::S32;

    /// `CreateDetector` with a callback that counts the peaks, with tracing on.
    fn detector_with_counter() -> (AmplitudePeakDetector, Arc<AtomicUsize>) {
        let count = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&count);
        let mut detector = AmplitudePeakDetector::new(Box::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }));
        detector.set_is_tracing_enabled_for_tests(true);
        (detector, count)
    }

    fn peaks(count: &Arc<AtomicUsize>) -> usize {
        count.load(Ordering::SeqCst)
    }

    /// `GetSilentAudioBus`.
    fn silent_bus() -> AudioBus<'static> {
        let mut bus = AudioBus::create(CHANNELS, FRAMES as i32);
        bus.zero();
        bus
    }

    /// `GetAudioBusWithSetValue`: a bus that is silent except for one sample.
    fn bus_with_value(value: f32, channel: i32, index: usize) -> AudioBus<'static> {
        let mut bus = silent_bus();
        bus.channel_mut(channel)[index] = value;
        bus
    }

    /// `GetAudioBusWithLoudValue`.
    fn loud_bus() -> AudioBus<'static> {
        bus_with_value(LOUD_SAMPLE, 0, 0)
    }

    /// Encodes `value` as one sample of `format`, in native byte order.
    fn encode(format: SampleFormat, value: f32) -> Vec<u8> {
        match format {
            SampleFormat::U8 => {
                let sample = <FixedSampleTypeTraits<u8> as SampleTypeTraits>::from_float(value);
                vec![sample]
            }
            SampleFormat::S16 => {
                let sample = <FixedSampleTypeTraits<i16> as SampleTypeTraits>::from_float(value);
                sample.to_ne_bytes().to_vec()
            }
            SampleFormat::S32 => {
                let sample = <FixedSampleTypeTraits<i32> as SampleTypeTraits>::from_float(value);
                sample.to_ne_bytes().to_vec()
            }
            SampleFormat::F32 => value.to_ne_bytes().to_vec(),
            other => panic!("no samples of {other:?}"),
        }
    }

    /// The zero point of `format`, encoded: `kZeroPointValue`.
    fn silence(format: SampleFormat) -> Vec<u8> {
        match format {
            SampleFormat::U8 => {
                vec![<FixedSampleTypeTraits<u8> as SampleTypeTraits>::ZERO_POINT_VALUE]
            }
            SampleFormat::S16 => {
                (<FixedSampleTypeTraits<i16> as SampleTypeTraits>::ZERO_POINT_VALUE)
                    .to_ne_bytes()
                    .to_vec()
            }
            SampleFormat::S32 => {
                (<FixedSampleTypeTraits<i32> as SampleTypeTraits>::ZERO_POINT_VALUE)
                    .to_ne_bytes()
                    .to_vec()
            }
            SampleFormat::F32 => 0.0f32.to_ne_bytes().to_vec(),
            other => panic!("no samples of {other:?}"),
        }
    }

    /// `kFrames` copies of one encoded sample.
    fn samples(value: &[u8]) -> Vec<u8> {
        value.repeat(FRAMES)
    }

    /// `kFrames` samples of silence, with sample `index` set to `value`.
    fn data_with_value(format: SampleFormat, value: f32, index: usize) -> Vec<u8> {
        let size = usize::try_from(sample_format_to_bytes_per_channel(format)).unwrap_or_default();
        let mut data = samples(&silence(format));
        let encoded = encode(format, value);
        data[index * size..(index + 1) * size].copy_from_slice(&encoded);
        data
    }

    /// `AmplitudePeakDetectorTest::RunSimpleDetectionTest` on buses: the peak
    /// is at each of six positions, and must be found (or not) at each one.
    fn run_simple_bus_detection(value: f32, expect_peak: bool, message: &str) {
        let locations = [
            (0, 0),
            (0, FRAMES / 2),
            (0, FRAMES - 1),
            (CHANNELS - 1, 0),
            (CHANNELS - 1, FRAMES / 2),
            (CHANNELS - 1, FRAMES - 1),
        ];
        for (channel, index) in locations {
            let (detector, count) = detector_with_counter();
            let bus = bus_with_value(value, channel, index);
            detector.find_peak_bus(&bus);
            if expect_peak {
                assert!(peaks(&count) >= 1, "{message}");
            } else {
                assert_eq!(peaks(&count), 0, "{message}");
            }
        }
    }

    /// `RunSimpleDetectionTest<SampleType>`: the value is at the start of the
    /// data, then at its end.
    fn run_simple_detection(format: SampleFormat, value: f32, expect_peak: bool, message: &str) {
        for index in [0, FRAMES - 1] {
            let (detector, count) = detector_with_counter();
            detector.find_peak(&data_with_value(format, value, index), format);
            if expect_peak {
                assert!(peaks(&count) >= 1, "{message}");
            } else {
                assert_eq!(peaks(&count), 0, "{message}");
            }
        }
    }

    // TEST_F(AmplitudePeakDetectorTest, Constructor)
    #[test]
    fn constructor() {
        // The callback is not run by default: nothing has been found yet.
        let (_detector, count) = detector_with_counter();
        assert_eq!(peaks(&count), 0);
    }

    // TEST_F(AmplitudePeakDetectorTest, NoPeaks_Silent)
    #[test]
    fn no_peaks_silent() {
        let (detector, count) = detector_with_counter();
        detector.find_peak_bus(&silent_bus());
        assert_eq!(
            peaks(&count),
            0,
            "No peaks should be detected for silent data"
        );
    }

    // TEST_F(AmplitudePeakDetectorTest, NoPeaks_QuietValue)
    #[test]
    fn no_peaks_quiet_value() {
        run_simple_bus_detection(
            QUIET_SAMPLE,
            false,
            "No peaks should be detected for positive quiet data",
        );
        run_simple_bus_detection(
            -QUIET_SAMPLE,
            false,
            "No peaks should be detected for negative quiet data",
        );
    }

    // TEST_F(AmplitudePeakDetectorTest, Peaks_LoudValue)
    #[test]
    fn peaks_loud_value() {
        run_simple_bus_detection(
            LOUD_SAMPLE,
            true,
            "Peaks should be detected for positive loud data",
        );
        run_simple_bus_detection(
            -LOUD_SAMPLE,
            true,
            "Peaks should be detected for negative loud data",
        );
    }

    // TEST_F(AmplitudePeakDetectorTest, Sequence_SilenceAndQuiet)
    #[test]
    fn sequence_silence_and_quiet() {
        let silent = silent_bus();
        let quiet = bus_with_value(QUIET_SAMPLE, 0, 0);
        let (detector, count) = detector_with_counter();
        // Peaks are never detected in silent and quiet samples.
        detector.find_peak_bus(&silent);
        detector.find_peak_bus(&quiet);
        detector.find_peak_bus(&silent);
        detector.find_peak_bus(&quiet);
        assert_eq!(peaks(&count), 0);
    }

    // TEST_F(AmplitudePeakDetectorTest, Sequence_ShortPeak)
    #[test]
    fn sequence_short_peak() {
        let silent = silent_bus();
        let loud = loud_bus();
        let (detector, count) = detector_with_counter();
        detector.find_peak_bus(&silent);
        assert_eq!(peaks(&count), 0);
        // A peak is found at once.
        detector.find_peak_bus(&loud);
        assert_eq!(peaks(&count), 1);
        // Exiting the peak does not run the callback.
        detector.find_peak_bus(&silent);
        assert_eq!(peaks(&count), 1);
        // The callback runs again when another peak is found.
        detector.find_peak_bus(&loud);
        assert_eq!(peaks(&count), 2);
    }

    // TEST_F(AmplitudePeakDetectorTest, Sequence_LongPeak)
    #[test]
    fn sequence_long_peak() {
        let silent = silent_bus();
        let loud = loud_bus();
        let (detector, count) = detector_with_counter();
        detector.find_peak_bus(&silent);
        assert_eq!(peaks(&count), 0);
        // A long peak runs the callback only once.
        detector.find_peak_bus(&loud);
        detector.find_peak_bus(&loud);
        detector.find_peak_bus(&loud);
        assert_eq!(peaks(&count), 1);
        // Exiting the peak does not run the callback.
        detector.find_peak_bus(&silent);
        assert_eq!(peaks(&count), 1);
    }

    // TEST_F(AmplitudePeakDetectorTest, NoTracing)
    #[test]
    fn no_tracing() {
        let loud = loud_bus();
        let (mut detector, count) = detector_with_counter();
        detector.set_is_tracing_enabled_for_tests(false);
        // Callbacks are not run when tracing is disabled.
        detector.find_peak_bus(&loud);
        assert_eq!(peaks(&count), 0);
    }

    /// `SampleAmplitudePeakDetector, NoPeaks_Silent` for one sample format:
    /// `VerifyNoPeaksFoundInSilence`.
    fn no_peaks_silent_for(format: SampleFormat) {
        let data = samples(&silence(format));
        let (detector, count) = detector_with_counter();
        detector.find_peak(&data, format);
        assert_eq!(
            peaks(&count),
            0,
            "No peak should be detected in zeroed values"
        );
    }

    /// `SampleAmplitudePeakDetector, NoPeaks_Quiet` for one sample format.
    fn no_peaks_quiet_for(format: SampleFormat) {
        let message = "No peaks detected from quiet values";
        run_simple_detection(format, QUIET_SAMPLE, false, message);
        run_simple_detection(format, -QUIET_SAMPLE, false, message);
    }

    /// `SampleAmplitudePeakDetector, Peaks_Loud` for one sample format.
    fn peaks_loud_for(format: SampleFormat) {
        let message = "Peaks detected in loud values";
        run_simple_detection(format, LOUD_SAMPLE, true, message);
        run_simple_detection(format, -LOUD_SAMPLE, true, message);
    }

    /// Defines the three `TEST_P`s of `SampleAmplitudePeakDetector` for one
    /// sample format, as `INSTANTIATE_TEST_SUITE_P` does for each value.
    macro_rules! sample_format_tests {
        ($module:ident, $format:ident) => {
            mod $module {
                use super::*;

                #[test]
                fn no_peaks_silent() {
                    no_peaks_silent_for(SampleFormat::$format);
                }

                #[test]
                fn no_peaks_quiet() {
                    no_peaks_quiet_for(SampleFormat::$format);
                }

                #[test]
                fn peaks_loud() {
                    peaks_loud_for(SampleFormat::$format);
                }
            }
        };
    }

    // INSTANTIATE_TEST_SUITE_P(SampleAmplitudePeakDetector, ...) with
    // kSampleFormatU8, kSampleFormatS16, kSampleFormatS32, kSampleFormatF32.
    sample_format_tests!(sample_format_u8, U8);
    sample_format_tests!(sample_format_s16, S16);
    sample_format_tests!(sample_format_s32, S32);
    sample_format_tests!(sample_format_f32, F32);

    // TEST_F(SampleAmplitudePeakDetector, Sequence_SilenceAndQuiet)
    #[test]
    fn samples_sequence_silence_and_quiet() {
        let silent_data = samples(&silence(SAMPLE_FORMAT));
        let quiet_data = samples(&encode(SAMPLE_FORMAT, QUIET_SAMPLE));
        let (detector, count) = detector_with_counter();
        // Peaks are never detected in silent and quiet samples.
        detector.find_peak(&silent_data, SAMPLE_FORMAT);
        detector.find_peak(&quiet_data, SAMPLE_FORMAT);
        detector.find_peak(&silent_data, SAMPLE_FORMAT);
        detector.find_peak(&quiet_data, SAMPLE_FORMAT);
        assert_eq!(peaks(&count), 0);
    }

    // TEST_F(SampleAmplitudePeakDetector, Sequence_ShortPeak)
    #[test]
    fn samples_sequence_short_peak() {
        let silent_data = samples(&silence(SAMPLE_FORMAT));
        let loud_data = samples(&encode(SAMPLE_FORMAT, LOUD_SAMPLE));
        let (detector, count) = detector_with_counter();
        detector.find_peak(&silent_data, SAMPLE_FORMAT);
        assert_eq!(peaks(&count), 0);
        // A peak is found at once.
        detector.find_peak(&loud_data, SAMPLE_FORMAT);
        assert_eq!(peaks(&count), 1);
        // Exiting the peak does not run the callback.
        detector.find_peak(&silent_data, SAMPLE_FORMAT);
        assert_eq!(peaks(&count), 1);
        // The callback runs again when another peak is found.
        detector.find_peak(&loud_data, SAMPLE_FORMAT);
        assert_eq!(peaks(&count), 2);
    }

    // TEST_F(SampleAmplitudePeakDetector, Sequence_LongPeak)
    #[test]
    fn samples_sequence_long_peak() {
        let silent_data = samples(&silence(SAMPLE_FORMAT));
        let loud_data = samples(&encode(SAMPLE_FORMAT, LOUD_SAMPLE));
        let (detector, count) = detector_with_counter();
        detector.find_peak(&silent_data, SAMPLE_FORMAT);
        assert_eq!(peaks(&count), 0);
        // A long peak runs the callback only once.
        detector.find_peak(&loud_data, SAMPLE_FORMAT);
        detector.find_peak(&loud_data, SAMPLE_FORMAT);
        detector.find_peak(&loud_data, SAMPLE_FORMAT);
        assert_eq!(peaks(&count), 1);
        // Exiting the peak does not run the callback.
        detector.find_peak(&silent_data, SAMPLE_FORMAT);
        assert_eq!(peaks(&count), 1);
    }

    // TEST_F(SampleAmplitudePeakDetector, NoTracing)
    #[test]
    fn samples_no_tracing() {
        let loud_data = samples(&encode(SAMPLE_FORMAT, LOUD_SAMPLE));
        let (mut detector, count) = detector_with_counter();
        detector.set_is_tracing_enabled_for_tests(false);
        // Callbacks are not run when tracing is disabled.
        detector.find_peak(&loud_data, SAMPLE_FORMAT);
        assert_eq!(peaks(&count), 0);
    }

    #[test]
    #[should_panic]
    fn sample_data_must_hold_whole_samples() {
        let (detector, _count) = detector_with_counter();
        detector.find_peak(&[0u8; 5], SampleFormat::S32);
    }
}
