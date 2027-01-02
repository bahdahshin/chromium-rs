// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/renderer/accessibility/read_anything/read_aloud_app_model.{h,cc}`.
//!
//! The model holds the state of Read Aloud for the Read Anything WebUI app. The
//! histogram functions and the single sample metrics are the trait
//! [`ReadAloudMetrics`]. The time is a [`Clock`], so that tests can move it.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// `read_anything::mojom::HighlightGranularity`, from
/// `chrome/common/read_anything/read_anything_webui_enums.mojom`. The mojom
/// enum is not in `chromium-mojom`, so it is ported here. `On` is the
/// `[Default]` value, which the C++ names `kDefaultValue`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum HighlightGranularity {
    /// Automatically selects highlighting granularity based on voice speed.
    #[default]
    On = 0,
    /// Turns off all highlighting.
    Off = 1,
    /// Attempts to select a particular granularity, regardless of voice speed.
    Word = 2,
    Phrase = 3,
    Sentence = 4,
}

impl HighlightGranularity {
    /// `kDefaultValue` of the generated enum.
    pub const DEFAULT_VALUE: Self = Self::On;
}

/// Enum for logging when speech is stopped and why. The values are persisted
/// to logs. Entries should not be renumbered and numeric values should never
/// be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ReadAloudStopSource {
    Button = 0,
    KeyboardShortcut = 1,
    CloseReadingMode = 2,
    CloseTabOrWindow = 3,
    ReloadPage = 4,
    ChangePage = 5,
    EngineInterrupt = 6,
    EngineError = 7,
    FinishContent = 8,
    LockChromeosDevice = 9,
    UnexpectedUpdateContent = 10,
}

impl ReadAloudStopSource {
    /// `kMinValue`.
    pub const MIN_VALUE: Self = Self::Button;
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UnexpectedUpdateContent;
}

/// The playback context of a speech session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ReadAnythingPlaybackContext {
    SidePanel = 0,
    Immersive = 1,
}

impl ReadAnythingPlaybackContext {
    /// `kMinValue`.
    pub const MIN_VALUE: Self = Self::SidePanel;
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Immersive;
}

pub const SPEECH_STOP_SOURCE_HISTOGRAM_NAME: &str = "Accessibility.ReadAnything.SpeechStopSource";
pub const AUDIO_START_TIME_FAILURE_HISTOGRAM_NAME: &str =
    "Accessibility.ReadAnything.AudioStartTime.Failure";
pub const AUDIO_START_TIME_SUCCESS_HISTOGRAM_NAME: &str =
    "Accessibility.ReadAnything.AudioStartTime.Success";
pub const PLAYBACK_CONTEXT_HISTOGRAM_NAME: &str =
    "Accessibility.ReadAnything.ReadAloud.PlaybackContext";

/// A `base::SingleSampleMetric`. It records the last sample when it is
/// destroyed.
pub trait SingleSampleMetric {
    fn set_sample(&mut self, sample: i32);
}

/// The histogram functions and the single sample metrics that the model calls.
pub trait ReadAloudMetrics {
    /// `base::UmaHistogramEnumeration`. `sample` is the numeric value.
    fn uma_histogram_enumeration(&self, name: &str, sample: i64);
    /// `base::UmaHistogramLongTimes`.
    fn uma_histogram_long_times(&self, name: &str, delay: TimeDelta);
    /// `base::SingleSampleMetricsFactory::CreateCustomCountsMetric`.
    fn create_custom_counts_metric(
        &self,
        name: &str,
        min_sample: i32,
        max_sample: i32,
        buckets: u32,
    ) -> Box<dyn SingleSampleMetric>;
}

/// The [`ReadAloudMetrics`] that record into [`Histograms`].
#[derive(Clone, Debug, Default)]
pub struct HistogramMetrics {
    histograms: Histograms,
}

impl HistogramMetrics {
    pub fn new(histograms: Histograms) -> Self {
        Self { histograms }
    }
}

/// A single sample metric that records into [`Histograms`] when it is dropped,
/// as the C++ one does. A metric without a sample records nothing.
struct HistogramSingleSample {
    histograms: Histograms,
    name: String,
    sample: Option<i32>,
}

impl SingleSampleMetric for HistogramSingleSample {
    fn set_sample(&mut self, sample: i32) {
        self.sample = Some(sample);
    }
}

impl Drop for HistogramSingleSample {
    fn drop(&mut self) {
        if let Some(sample) = self.sample {
            self.histograms.record(&self.name, i64::from(sample));
        }
    }
}

impl ReadAloudMetrics for HistogramMetrics {
    fn uma_histogram_enumeration(&self, name: &str, sample: i64) {
        self.histograms.record(name, sample);
    }

    fn uma_histogram_long_times(&self, name: &str, delay: TimeDelta) {
        self.histograms.record(name, delay.in_millis());
    }

    fn create_custom_counts_metric(
        &self,
        name: &str,
        _min_sample: i32,
        _max_sample: i32,
        _buckets: u32,
    ) -> Box<dyn SingleSampleMetric> {
        Box::new(HistogramSingleSample {
            histograms: self.histograms.clone(),
            name: name.to_owned(),
            sample: None,
        })
    }
}

/// Holds the state related to Read Aloud for the `ReadAnythingAppController` of
/// the Read Anything WebUI app.
pub struct ReadAloudAppModel {
    clock: Rc<dyn Clock>,
    metrics: Rc<dyn ReadAloudMetrics>,

    /// Whether Read Aloud speech was initiated. Audio may or may not have
    /// actually started output.
    speech_playing: bool,
    /// Whether audio for Read Aloud is actually playing.
    audio_currently_playing: bool,
    /// The current speech rate for reading aloud.
    speech_rate: f64,
    /// The languages that the user has enabled for reading aloud.
    languages_enabled_in_pref: Vec<String>,
    /// The user's preferred voices. Maps from a language to the last chosen voice
    /// for that language.
    voices: BTreeMap<String, String>,
    /// The current granularity used for the reading highlight.
    highlight_granularity: HighlightGranularity,
    /// The default language code, used as a fallback in case the page language is
    /// invalid.
    default_language_code: String,

    min_sample: i32,
    max_sample: i32,
    buckets: u32,
    /// Every metric that is logged on destruction, with its session count.
    metric_to_count_map: BTreeMap<String, i64>,
    metric_to_single_sample: BTreeMap<String, Box<dyn SingleSampleMetric>>,

    /// The time when the speech becomes active.
    speech_active_time: TimeTicks,

    /// The context is set at playback start.
    current_session_context_for_testing: ReadAnythingPlaybackContext,
}

impl ReadAloudAppModel {
    /// Makes the model, and resets its single sample metrics. This logs the
    /// metrics of a previous model, as the C++ constructor does.
    pub fn new(clock: Rc<dyn Clock>, metrics: Rc<dyn ReadAloudMetrics>) -> Self {
        let metric_to_count_map = [
            "Accessibility.ReadAnything.ReadAloudNextButtonSessionCount",
            "Accessibility.ReadAnything.ReadAloudPauseSessionCount",
            "Accessibility.ReadAnything.ReadAloudPlaySessionCount",
            "Accessibility.ReadAnything.ReadAloudPlayFromLineFocusSessionCount",
            "Accessibility.ReadAnything.ReadAloudPlayFromSelectionSessionCount",
            "Accessibility.ReadAnything.ReadAloudPreviousButtonSessionCount",
            "Accessibility.ReadAnything.ReadAloud.VoiceLanguageChange",
        ]
        .into_iter()
        .map(|name| (name.to_owned(), 0_i64))
        .collect();
        let mut model = Self {
            clock,
            metrics,
            speech_playing: false,
            audio_currently_playing: false,
            speech_rate: 1.0,
            languages_enabled_in_pref: Vec::new(),
            voices: BTreeMap::new(),
            highlight_granularity: HighlightGranularity::DEFAULT_VALUE,
            default_language_code: "en".to_owned(),
            min_sample: 0,
            max_sample: 1000,
            buckets: 50,
            metric_to_count_map,
            metric_to_single_sample: BTreeMap::new(),
            speech_active_time: TimeTicks::default(),
            current_session_context_for_testing: ReadAnythingPlaybackContext::SidePanel,
        };
        // Each single sample metric records its sample when it is destroyed, so
        // destroying this model records a sample (usually 0) even if Reading Mode
        // was never shown or its session was already recorded.
        model.reset_and_log_single_sample_metrics();
        model
    }

    pub fn speech_playing(&self) -> bool {
        self.speech_playing
    }

    pub fn set_speech_playing(&mut self, is_playing: bool) {
        if is_playing {
            self.speech_active_time = self.clock.now_ticks();
        }
        self.speech_playing = is_playing;
    }

    pub fn current_session_context_for_testing(&self) -> ReadAnythingPlaybackContext {
        self.current_session_context_for_testing
    }

    pub fn audio_currently_playing(&self) -> bool {
        self.audio_currently_playing
    }

    pub fn set_audio_currently_playing(&mut self, is_playing: bool) {
        if is_playing {
            self.log_audio_delay(true);
        }
        self.audio_currently_playing = is_playing;
    }

    pub fn speech_rate(&self) -> f64 {
        self.speech_rate
    }

    pub fn set_speech_rate(&mut self, rate: f64) {
        self.speech_rate = rate;
    }

    pub fn languages_enabled_in_pref(&self) -> &[String] {
        &self.languages_enabled_in_pref
    }

    /// Adds `lang` to the enabled languages, or removes every entry of it.
    pub fn set_language_enabled(&mut self, lang: &str, enabled: bool) {
        if enabled {
            self.languages_enabled_in_pref.push(lang.to_owned());
        } else {
            self.languages_enabled_in_pref.retain(|l| l != lang);
        }
    }

    pub fn voices(&self) -> &BTreeMap<String, String> {
        &self.voices
    }

    pub fn set_voice(&mut self, voice: &str, lang: &str) {
        self.voices.insert(lang.to_owned(), voice.to_owned());
    }

    pub fn highlight_granularity(&self) -> HighlightGranularity {
        self.highlight_granularity
    }

    pub fn set_highlight_granularity(&mut self, granularity: HighlightGranularity) {
        self.highlight_granularity = granularity;
    }

    pub fn default_language_code(&self) -> &str {
        &self.default_language_code
    }

    pub fn set_default_language_code(&mut self, code: &str) {
        self.default_language_code = code.to_owned();
    }

    pub fn is_highlight_on(&self) -> bool {
        self.highlight_granularity != HighlightGranularity::Off
    }

    pub fn on_settings_restored_from_prefs(
        &mut self,
        speech_rate: f64,
        languages_enabled_in_pref: Vec<String>,
        voices: BTreeMap<String, String>,
        granularity: HighlightGranularity,
    ) {
        self.speech_rate = speech_rate;
        self.languages_enabled_in_pref = languages_enabled_in_pref;
        self.voices = voices;
        self.highlight_granularity = granularity;
    }

    /// Destroys the single sample metrics, which log their samples, and makes
    /// new ones from zero.
    pub fn reset_and_log_single_sample_metrics(&mut self) {
        // Dropped before the new metrics are made: each one records in its
        // destructor.
        let old = std::mem::take(&mut self.metric_to_single_sample);
        drop(old);
        let names: Vec<String> = self.metric_to_count_map.keys().cloned().collect();
        for metric in names {
            self.metric_to_count_map.insert(metric.clone(), 0);
            let mut sample_metric = self.metrics.create_custom_counts_metric(
                &metric,
                self.min_sample,
                self.max_sample,
                self.buckets,
            );
            sample_metric.set_sample(self.min_sample);
            self.metric_to_single_sample.insert(metric, sample_metric);
        }
    }

    /// Updates the session count for `metric_name`. The count is logged once the
    /// metric is destroyed. Names that are not in the map are ignored.
    pub fn increment_metric(&mut self, metric_name: &str) {
        let Some(count) = self.metric_to_count_map.get_mut(metric_name) else {
            return;
        };
        *count += 1;
        let value = *count;
        // Update the count that will be logged on destruction. The C++ narrows
        // the count to int.
        if let Some(sample_metric) = self.metric_to_single_sample.get_mut(metric_name) {
            sample_metric.set_sample(value as i32);
        }
    }

    pub fn log_speech_stop(&mut self, source: ReadAloudStopSource) {
        self.metrics
            .uma_histogram_enumeration(SPEECH_STOP_SOURCE_HISTOGRAM_NAME, source as i64);
        // If speech started but audio is not playing yet when speech is stopped,
        // log the audio delay, indicating that the user may have stopped speech
        // because audio was not starting.
        if self.speech_playing && !self.audio_currently_playing {
            self.log_audio_delay(false);
        }
    }

    fn log_audio_delay(&self, success: bool) {
        let delay = self.clock.now_ticks() - self.speech_active_time;
        if success {
            self.metrics
                .uma_histogram_long_times(AUDIO_START_TIME_SUCCESS_HISTOGRAM_NAME, delay);
        } else {
            self.metrics
                .uma_histogram_long_times(AUDIO_START_TIME_FAILURE_HISTOGRAM_NAME, delay);
        }
    }

    /// Functionally acts as a session-start setter and logger. This is safe
    /// because the playback context stays constant, and this is only called once
    /// per speech session.
    pub fn log_playback_context(&mut self, context: ReadAnythingPlaybackContext) {
        self.current_session_context_for_testing = context;
        self.metrics
            .uma_histogram_enumeration(PLAYBACK_CONTEXT_HISTOGRAM_NAME, context as i64);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use chromium_base::metrics::Histograms;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;

    use super::{
        HighlightGranularity, HistogramMetrics, ReadAloudAppModel, ReadAloudMetrics,
        ReadAloudStopSource, ReadAnythingPlaybackContext, AUDIO_START_TIME_FAILURE_HISTOGRAM_NAME,
        AUDIO_START_TIME_SUCCESS_HISTOGRAM_NAME, PLAYBACK_CONTEXT_HISTOGRAM_NAME,
        SPEECH_STOP_SOURCE_HISTOGRAM_NAME,
    };

    struct Fixture {
        queue: TaskQueue,
        histograms: Histograms,
        model: ReadAloudAppModel,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let histograms = Histograms::default();
            let metrics: Rc<dyn ReadAloudMetrics> =
                Rc::new(HistogramMetrics::new(histograms.clone()));
            let model = ReadAloudAppModel::new(Rc::new(queue.clone()), metrics);
            Self {
                queue,
                histograms,
                model,
            }
        }
    }

    /// `HistogramTester::ExpectUniqueSample`: the histogram has only `sample`,
    /// `count` times.
    fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64, count: usize) {
        assert_eq!(histograms.samples(name), vec![sample; count], "{name}");
    }

    /// `HistogramTester::ExpectUniqueTimeSample`.
    fn expect_unique_time_sample(
        histograms: &Histograms,
        name: &str,
        delay: TimeDelta,
        count: usize,
    ) {
        expect_unique_sample(histograms, name, delay.in_millis(), count);
    }

    fn expect_total_count(histograms: &Histograms, name: &str, count: usize) {
        assert_eq!(histograms.total(name), count, "{name}");
    }

    fn expect_bucket_count(histograms: &Histograms, name: &str, sample: i64, count: usize) {
        assert_eq!(histograms.count(name, sample), count, "{name} = {sample}");
    }

    #[test]
    fn log_speech_stop_audio_did_not_start_logs_delay() {
        let mut fixture = Fixture::new();
        fixture.model.set_speech_playing(true);
        let delay = TimeDelta::from_millis(25);
        fixture.queue.fast_forward_by(delay);
        let source = ReadAloudStopSource::CloseReadingMode;

        fixture.model.log_speech_stop(source);

        expect_unique_sample(
            &fixture.histograms,
            SPEECH_STOP_SOURCE_HISTOGRAM_NAME,
            source as i64,
            1,
        );
        expect_unique_time_sample(
            &fixture.histograms,
            AUDIO_START_TIME_FAILURE_HISTOGRAM_NAME,
            delay,
            1,
        );
        expect_total_count(
            &fixture.histograms,
            AUDIO_START_TIME_SUCCESS_HISTOGRAM_NAME,
            0,
        );
    }

    #[test]
    fn log_speech_stop_audio_did_start_does_not_log_delay() {
        let mut fixture = Fixture::new();
        fixture.model.set_speech_playing(true);
        let delay = TimeDelta::from_millis(12);
        fixture.queue.fast_forward_by(delay);
        fixture.model.set_audio_currently_playing(true);
        // The C++ test creates its HistogramTester here, after the audio delay
        // above was recorded. The samples from before are the baseline.
        let success_baseline = fixture
            .histograms
            .total(AUDIO_START_TIME_SUCCESS_HISTOGRAM_NAME);
        let source = ReadAloudStopSource::CloseReadingMode;

        fixture.model.log_speech_stop(source);

        expect_unique_sample(
            &fixture.histograms,
            SPEECH_STOP_SOURCE_HISTOGRAM_NAME,
            source as i64,
            1,
        );
        assert_eq!(
            fixture
                .histograms
                .total(AUDIO_START_TIME_SUCCESS_HISTOGRAM_NAME),
            success_baseline
        );
        expect_total_count(
            &fixture.histograms,
            AUDIO_START_TIME_FAILURE_HISTOGRAM_NAME,
            0,
        );
    }

    #[test]
    fn log_speech_stop_logs_stop_source_with_speech_not_playing() {
        let mut fixture = Fixture::new();
        let source = ReadAloudStopSource::FinishContent;

        fixture.model.log_speech_stop(source);

        expect_unique_sample(
            &fixture.histograms,
            SPEECH_STOP_SOURCE_HISTOGRAM_NAME,
            source as i64,
            1,
        );
    }

    #[test]
    fn log_speech_stop_logs_stop_source_with_speech_playing() {
        let mut fixture = Fixture::new();
        fixture.model.set_speech_playing(true);
        let source = ReadAloudStopSource::FinishContent;

        fixture.model.log_speech_stop(source);

        expect_unique_sample(
            &fixture.histograms,
            SPEECH_STOP_SOURCE_HISTOGRAM_NAME,
            source as i64,
            1,
        );
    }

    #[test]
    fn set_audio_currently_playing_logs_delay() {
        let mut fixture = Fixture::new();
        fixture.model.set_speech_playing(true);
        let delay = TimeDelta::from_millis(27);
        fixture.queue.fast_forward_by(delay);

        fixture.model.set_audio_currently_playing(true);

        expect_total_count(&fixture.histograms, SPEECH_STOP_SOURCE_HISTOGRAM_NAME, 0);
        expect_unique_time_sample(
            &fixture.histograms,
            AUDIO_START_TIME_SUCCESS_HISTOGRAM_NAME,
            delay,
            1,
        );
        expect_total_count(
            &fixture.histograms,
            AUDIO_START_TIME_FAILURE_HISTOGRAM_NAME,
            0,
        );
    }

    #[test]
    fn on_settings_restored_from_prefs() {
        let mut fixture = Fixture::new();
        let voices = BTreeMap::from([
            ("en".to_owned(), "Mulan".to_owned()),
            ("fr".to_owned(), "Shang".to_owned()),
        ]);
        fixture.model.on_settings_restored_from_prefs(
            1.5,
            vec!["en".to_owned(), "fr".to_owned()],
            voices.clone(),
            HighlightGranularity::Word,
        );

        assert_eq!(fixture.model.speech_rate(), 1.5);
        assert_eq!(fixture.model.languages_enabled_in_pref(), ["en", "fr"]);
        assert_eq!(fixture.model.voices(), &voices);
        assert_eq!(
            fixture.model.highlight_granularity(),
            HighlightGranularity::Word
        );
    }

    #[test]
    fn speech_playing() {
        let mut fixture = Fixture::new();
        assert!(!fixture.model.speech_playing());

        fixture.model.set_speech_playing(true);
        assert!(fixture.model.speech_playing());

        fixture.model.set_speech_playing(false);
        assert!(!fixture.model.speech_playing());
    }

    #[test]
    fn speech_rate() {
        let mut fixture = Fixture::new();
        assert_eq!(fixture.model.speech_rate(), 1.0);

        let speech_rate1 = 0.5;
        fixture.model.set_speech_rate(speech_rate1);
        assert_eq!(fixture.model.speech_rate(), speech_rate1);

        let speech_rate2 = 1.2;
        fixture.model.set_speech_rate(speech_rate2);
        assert_eq!(fixture.model.speech_rate(), speech_rate2);
    }

    #[test]
    fn enabled_languages() {
        let mut fixture = Fixture::new();
        assert!(fixture.model.languages_enabled_in_pref().is_empty());

        let enabled_lang = "fr";
        fixture.model.set_language_enabled(enabled_lang, true);
        assert!(fixture
            .model
            .languages_enabled_in_pref()
            .iter()
            .any(|lang| lang == enabled_lang));

        fixture.model.set_language_enabled(enabled_lang, false);
        assert!(!fixture
            .model
            .languages_enabled_in_pref()
            .iter()
            .any(|lang| lang == enabled_lang));
    }

    #[test]
    fn voices() {
        let mut fixture = Fixture::new();
        assert!(fixture.model.voices().is_empty());

        let lang1 = "pt-br";
        let voice1 = "Mulan";
        let lang2 = "yue";
        let voice2 = "Shang";
        fixture.model.set_voice(voice1, lang1);
        fixture.model.set_voice(voice2, lang2);
        assert_eq!(
            fixture.model.voices(),
            &BTreeMap::from([
                (lang1.to_owned(), voice1.to_owned()),
                (lang2.to_owned(), voice2.to_owned()),
            ])
        );

        let voice3 = "Mushu";
        fixture.model.set_voice(voice3, lang2);
        assert_eq!(
            fixture.model.voices(),
            &BTreeMap::from([
                (lang1.to_owned(), voice1.to_owned()),
                (lang2.to_owned(), voice3.to_owned()),
            ])
        );
    }

    #[test]
    fn highlight() {
        let mut fixture = Fixture::new();
        assert_eq!(
            fixture.model.highlight_granularity(),
            HighlightGranularity::On
        );

        fixture
            .model
            .set_highlight_granularity(HighlightGranularity::Off);
        assert_eq!(
            fixture.model.highlight_granularity(),
            HighlightGranularity::Off
        );
        assert!(!fixture.model.is_highlight_on());

        fixture
            .model
            .set_highlight_granularity(HighlightGranularity::On);
        assert_eq!(
            fixture.model.highlight_granularity(),
            HighlightGranularity::On
        );
        assert!(fixture.model.is_highlight_on());
    }

    #[test]
    fn default_language_code() {
        let mut fixture = Fixture::new();
        assert_eq!(fixture.model.default_language_code(), "en");

        let lang1 = "tr";
        fixture.model.set_default_language_code(lang1);
        assert_eq!(fixture.model.default_language_code(), lang1);

        let lang2 = "hi";
        fixture.model.set_default_language_code(lang2);
        assert_eq!(fixture.model.default_language_code(), lang2);
    }

    #[test]
    fn reset_and_log_single_sample_metrics() {
        let mut fixture = Fixture::new();
        let metrics = [
            "Accessibility.ReadAnything.ReadAloudPlaySessionCount",
            "Accessibility.ReadAnything.ReadAloudPauseSessionCount",
            "Accessibility.ReadAnything.ReadAloudNextButtonSessionCount",
            "Accessibility.ReadAnything.ReadAloudPreviousButtonSessionCount",
        ];

        let play_count_name = metrics[0];
        let pause_count_name = metrics[1];
        let next_button_count_name = metrics[2];
        let previous_button_count_name = metrics[3];

        // Play - pause - play
        fixture.model.increment_metric(play_count_name);
        fixture.model.increment_metric(pause_count_name);
        fixture.model.increment_metric(play_count_name);

        fixture.model.reset_and_log_single_sample_metrics();

        // Each metric has been logged once.
        for metric in metrics {
            expect_total_count(&fixture.histograms, metric, 1);
        }

        // ReadAloudPlaySessionCount has a single sample of 2.
        // ReadAloudPauseSessionCount has a single sample of 1.
        // ReadAloudNextButtonSessionCount and ReadAloudPreviousButtonSessionCount
        // each have a single sample of 0.
        expect_unique_sample(&fixture.histograms, play_count_name, 2, 1);
        expect_unique_sample(&fixture.histograms, pause_count_name, 1, 1);
        expect_unique_sample(&fixture.histograms, next_button_count_name, 0, 1);
        expect_unique_sample(&fixture.histograms, previous_button_count_name, 0, 1);

        // Increment in the new session.
        fixture.model.increment_metric(play_count_name);
        fixture.model.reset_and_log_single_sample_metrics();

        // Each metric has two total samples.
        for metric in metrics {
            expect_total_count(&fixture.histograms, metric, 2);
        }

        // ReadAloudPlaySessionCount should now have one sample of 1 and one sample
        // of 2.
        expect_bucket_count(&fixture.histograms, play_count_name, 1, 1);
        expect_bucket_count(&fixture.histograms, play_count_name, 2, 1);

        // ReadAloudPauseSessionCount should now have one sample of 1 and one sample
        // of 0.
        expect_bucket_count(&fixture.histograms, pause_count_name, 0, 1);
        expect_bucket_count(&fixture.histograms, pause_count_name, 1, 1);

        // ReadAloudNextButtonSessionCount and ReadAloudPreviousButtonSessionCount
        // each have two samples of 0.
        expect_bucket_count(&fixture.histograms, previous_button_count_name, 0, 2);
        expect_bucket_count(&fixture.histograms, next_button_count_name, 0, 2);
    }

    #[test]
    fn reset_and_log_single_sample_metrics_play_from_line_focus() {
        let mut fixture = Fixture::new();
        let line_focus_count_name =
            "Accessibility.ReadAnything.ReadAloudPlayFromLineFocusSessionCount";

        fixture.model.increment_metric(line_focus_count_name);

        fixture.model.reset_and_log_single_sample_metrics();

        expect_unique_sample(&fixture.histograms, line_focus_count_name, 1, 1);

        // In the new session with no increment, it should log a sample of 0.
        fixture.model.reset_and_log_single_sample_metrics();
        expect_total_count(&fixture.histograms, line_focus_count_name, 2);
        expect_bucket_count(&fixture.histograms, line_focus_count_name, 0, 1);
        expect_bucket_count(&fixture.histograms, line_focus_count_name, 1, 1);
    }

    #[test]
    fn log_playback_context() {
        let mut fixture = Fixture::new();

        // Side Panel.
        fixture
            .model
            .log_playback_context(ReadAnythingPlaybackContext::SidePanel);
        assert_eq!(
            fixture.model.current_session_context_for_testing(),
            ReadAnythingPlaybackContext::SidePanel
        );
        expect_unique_sample(
            &fixture.histograms,
            PLAYBACK_CONTEXT_HISTOGRAM_NAME,
            ReadAnythingPlaybackContext::SidePanel as i64,
            1,
        );

        // Immersive.
        fixture
            .model
            .log_playback_context(ReadAnythingPlaybackContext::Immersive);
        assert_eq!(
            fixture.model.current_session_context_for_testing(),
            ReadAnythingPlaybackContext::Immersive
        );
        expect_bucket_count(
            &fixture.histograms,
            PLAYBACK_CONTEXT_HISTOGRAM_NAME,
            ReadAnythingPlaybackContext::Immersive as i64,
            1,
        );
        expect_total_count(&fixture.histograms, PLAYBACK_CONTEXT_HISTOGRAM_NAME, 2);
    }
}
