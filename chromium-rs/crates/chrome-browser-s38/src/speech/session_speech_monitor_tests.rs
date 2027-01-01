// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/speech/session_speech_monitor_unittest.cc`.
//!
//! The C++ test uses `FakeSpeechSource` (`fake_speech_source.h`), `MockConversation`
//! (`test_utils.h`) and a mock task environment. The fakes are written here, and
//! the clock is a `TestClock`.

use std::cell::{Ref, RefCell};
use std::rc::Rc;

use chrome_browser_s18::ttc_core_speech_source::{
    Hypothesis, HypothesisCallback, SegmentResetCallback, SpeechSource, UnavailableCallback,
    WordTiming,
};
use chrome_browser_s18::ttc_core_states::Speaker;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, TimeDelta, TimeTicks};
use media_base_s1::audio_parameters::{AudioParameters, Format};
use media_base_s1::channel_layout::{ChannelLayout, ChannelLayoutConfig};

use super::session_speech_monitor::{
    AudioCaptureTapCallback, Conversation, SessionSpeechMonitor, SessionSpeechMonitorConfig,
    WordDetectedCallback, WordRetractedCallback, WordTimeUpdatedCallback,
};

const WORDS_DETECTED: &str = "Ttc.GetPointer.Speech.WordsDetectedPerTurn";
const WORDS_RETRACTED: &str = "Ttc.GetPointer.Speech.WordsRetractedPerTurn";

fn ms(n: i64) -> TimeDelta {
    TimeDelta::from_millis(n)
}

fn s(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n)
}

fn wt(text: &str, start_ms: i64, end_ms: i64) -> WordTiming {
    WordTiming {
        text: text.to_string(),
        audio_start_time: ms(start_ms),
        audio_end_time: ms(end_ms),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct DetectedEvent {
    slot_id: u64,
    word: String,
    time: TimeTicks,
}

fn ev(slot_id: u64, word: &str, time: TimeTicks) -> DetectedEvent {
    DetectedEvent {
        slot_id,
        word: word.to_string(),
        time,
    }
}

/// A fake `SpeechSource`. The test keeps a clone to emit through it.
#[derive(Clone, Default)]
struct FakeSource(Rc<RefCell<FakeSourceState>>);

#[derive(Default)]
struct FakeSourceState {
    started: bool,
    locale: String,
    on_hypothesis: Option<HypothesisCallback>,
    on_segment_reset: Option<SegmentResetCallback>,
    on_unavailable: Option<UnavailableCallback>,
    pushed_chunk_count: usize,
    pushed_sample_count: usize,
    stop_count: usize,
}

impl SpeechSource for FakeSource {
    fn start(
        &mut self,
        locale: &str,
        on_hypothesis: HypothesisCallback,
        on_segment_reset: SegmentResetCallback,
        on_unavailable: UnavailableCallback,
    ) {
        let mut state = self.0.borrow_mut();
        state.started = true;
        state.locale = locale.to_string();
        state.on_hypothesis = Some(on_hypothesis);
        state.on_segment_reset = Some(on_segment_reset);
        state.on_unavailable = Some(on_unavailable);
    }

    fn stop(&mut self) {
        let (hypothesis, reset, unavailable) = {
            let mut state = self.0.borrow_mut();
            state.stop_count += 1;
            state.started = false;
            (
                state.on_hypothesis.take(),
                state.on_segment_reset.take(),
                state.on_unavailable.take(),
            )
        };
        // The callbacks are dropped outside the borrow.
        drop((hypothesis, reset, unavailable));
    }

    fn push_audio_chunk(&mut self, pcm_data: &[i16], _params: &AudioParameters) {
        let mut state = self.0.borrow_mut();
        state.pushed_chunk_count += 1;
        state.pushed_sample_count += pcm_data.len();
    }
}

impl FakeSource {
    fn is_started(&self) -> bool {
        self.0.borrow().started
    }

    fn locale(&self) -> String {
        self.0.borrow().locale.clone()
    }

    fn pushed_chunk_count(&self) -> usize {
        self.0.borrow().pushed_chunk_count
    }

    fn pushed_sample_count(&self) -> usize {
        self.0.borrow().pushed_sample_count
    }

    fn stop_count(&self) -> usize {
        self.0.borrow().stop_count
    }

    /// Runs the hypothesis callback with `text`. The callback is taken out while
    /// it runs, so that a callback that stops the monitor can reach the source.
    fn emit_hypothesis(
        &self,
        text: &str,
        is_final: bool,
        audio_end_time: Option<TimeDelta>,
        word_timings: Vec<WordTiming>,
    ) {
        let callback = self.0.borrow_mut().on_hypothesis.take();
        let Some(mut callback) = callback else {
            return;
        };
        let hypothesis = Hypothesis {
            text,
            is_final,
            audio_end_time,
            word_timings,
        };
        callback(&hypothesis);
        let mut state = self.0.borrow_mut();
        if state.started && state.on_hypothesis.is_none() {
            state.on_hypothesis = Some(callback);
        }
    }

    fn emit_segment_reset(&self) {
        let callback = self.0.borrow_mut().on_segment_reset.take();
        if let Some(mut callback) = callback {
            callback();
            let mut state = self.0.borrow_mut();
            if state.started && state.on_segment_reset.is_none() {
                state.on_segment_reset = Some(callback);
            }
        }
    }

    fn emit_unavailable(&self) {
        let callback = self.0.borrow_mut().on_unavailable.take();
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// A fake `ttc::Conversation` that keeps the audio capture tap.
#[derive(Default)]
struct FakeConversation {
    tap: Option<AudioCaptureTapCallback>,
}

impl Conversation for FakeConversation {
    fn set_audio_capture_tap(&mut self, tap: Option<AudioCaptureTapCallback>) {
        self.tap = tap;
    }
}

/// A callback that a test can set after the monitor exists, run after each
/// word is recorded.
type Hook = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

fn run_hook(hook: &Hook) {
    let callback = hook.borrow().clone();
    if let Some(callback) = callback {
        callback();
    }
}

fn audio_params() -> AudioParameters {
    AudioParameters::new(
        Format::PcmLowLatency,
        ChannelLayoutConfig::new(ChannelLayout::Mono, 1),
        16000,
        1600,
    )
}

struct Fixture {
    clock: TestClock,
    histograms: Histograms,
    conversation: Rc<RefCell<FakeConversation>>,
    monitor: Rc<RefCell<Option<SessionSpeechMonitor>>>,
    source: Option<FakeSource>,
    detected: Rc<RefCell<Vec<DetectedEvent>>>,
    updated: Rc<RefCell<Vec<DetectedEvent>>>,
    retracted: Rc<RefCell<Vec<u64>>>,
    on_detected: Hook,
    on_updated: Hook,
}

impl Fixture {
    fn new() -> Self {
        Self {
            clock: TestClock::default(),
            histograms: Histograms::default(),
            conversation: Rc::new(RefCell::new(FakeConversation::default())),
            monitor: Rc::new(RefCell::new(None)),
            source: None,
            detected: Rc::new(RefCell::new(Vec::new())),
            updated: Rc::new(RefCell::new(Vec::new())),
            retracted: Rc::new(RefCell::new(Vec::new())),
            on_detected: Rc::new(RefCell::new(None)),
            on_updated: Rc::new(RefCell::new(None)),
        }
    }

    /// Creates a monitor, which starts to listen at once, in place of the one
    /// before it, if any.
    fn create_monitor(&mut self, locale: &str, speech_lag: TimeDelta) {
        self.source = None;
        let previous = self.monitor.borrow_mut().take();
        drop(previous);
        self.detected.borrow_mut().clear();
        self.updated.borrow_mut().clear();
        self.retracted.borrow_mut().clear();
        *self.on_detected.borrow_mut() = None;
        *self.on_updated.borrow_mut() = None;

        let source = FakeSource::default();
        self.source = Some(source.clone());

        let detected = Rc::clone(&self.detected);
        let hook = Rc::clone(&self.on_detected);
        let on_word_detected: WordDetectedCallback =
            Rc::new(move |slot_id: u64, word: &str, time: TimeTicks| {
                detected.borrow_mut().push(ev(slot_id, word, time));
                run_hook(&hook);
            });
        let retracted = Rc::clone(&self.retracted);
        let on_word_retracted: WordRetractedCallback = Rc::new(move |slot_id: u64| {
            retracted.borrow_mut().push(slot_id);
        });
        let updated = Rc::clone(&self.updated);
        let hook = Rc::clone(&self.on_updated);
        let on_word_time_updated: WordTimeUpdatedCallback =
            Rc::new(move |slot_id: u64, word: &str, time: TimeTicks| {
                updated.borrow_mut().push(ev(slot_id, word, time));
                run_hook(&hook);
            });
        let conversation: Rc<RefCell<dyn Conversation>> = self.conversation.clone();
        let monitor = SessionSpeechMonitor::new(
            conversation,
            Box::new(source),
            SessionSpeechMonitorConfig {
                locale: locale.to_string(),
                speech_lag,
                clock: Rc::new(self.clock.clone()),
                histograms: self.histograms.clone(),
                on_word_detected,
                on_word_retracted,
                on_word_time_updated: Some(on_word_time_updated),
            },
        );
        *self.monitor.borrow_mut() = Some(monitor);
    }

    fn create_default_monitor(&mut self) {
        self.create_monitor("en-US", ms(400));
    }

    fn monitor(&self) -> Ref<'_, SessionSpeechMonitor> {
        Ref::map(self.monitor.borrow(), |monitor| {
            monitor.as_ref().expect("a monitor exists")
        })
    }

    fn source(&self) -> FakeSource {
        self.source.clone().expect("a source exists")
    }

    fn tap(&self) -> Option<AudioCaptureTapCallback> {
        self.conversation.borrow().tap.clone()
    }

    fn has_tap(&self) -> bool {
        self.conversation.borrow().tap.is_some()
    }

    fn fast_forward_by(&self, delta: TimeDelta) {
        self.clock.advance(delta);
    }

    fn push_100_ms_audio(&self) {
        let params = audio_params();
        let chunk = vec![0i16; 1600];
        if let Some(tap) = self.tap() {
            tap(&chunk, &params);
        }
    }

    fn emit(&self, text: &str, is_final: bool) {
        self.source()
            .emit_hypothesis(text, is_final, None, Vec::new());
    }

    fn emit_audio_end(&self, text: &str, is_final: bool, audio_end_time: TimeDelta) {
        self.source()
            .emit_hypothesis(text, is_final, Some(audio_end_time), Vec::new());
    }

    fn emit_timed(
        &self,
        text: &str,
        is_final: bool,
        audio_end_time: Option<TimeDelta>,
        word_timings: Vec<WordTiming>,
    ) {
        self.source()
            .emit_hypothesis(text, is_final, audio_end_time, word_timings);
    }

    fn detected_events(&self) -> Vec<DetectedEvent> {
        self.detected.borrow().clone()
    }

    fn updated_events(&self) -> Vec<DetectedEvent> {
        self.updated.borrow().clone()
    }

    fn retracted_ids(&self) -> Vec<u64> {
        self.retracted.borrow().clone()
    }

    fn now(&self) -> TimeTicks {
        self.clock.now_ticks()
    }
}

#[test]
fn forwards_audio_and_uses_speech_lag() {
    let mut fx = Fixture::new();
    fx.create_monitor("en-US", ms(400));
    assert!(fx.source().is_started());
    assert_eq!(fx.source().locale(), "en-US");
    assert!(fx.has_tap());

    fx.push_100_ms_audio();
    assert_eq!(fx.source().pushed_chunk_count(), 1);
    assert_eq!(fx.source().pushed_sample_count(), 1600);

    let now = fx.now();
    fx.emit("what is this", false);
    assert_eq!(fx.detected_events(), [ev(1, "this", now - ms(400))]);
    assert!(fx.retracted_ids().is_empty());

    fx.emit("what is that", true);
    assert_eq!(fx.retracted_ids(), [1]);
    assert_eq!(fx.detected_events().len(), 2);
    assert_eq!(fx.detected_events()[1].word, "that");
}

#[test]
fn uses_audio_end_time_when_provided() {
    let mut fx = Fixture::new();
    fx.create_monitor("en-US", ms(400));
    // Push 500 ms of audio; the last chunk arrives at t0 + 500 ms.
    let t0 = fx.now();
    for _ in 0..5 {
        fx.fast_forward_by(ms(100));
        fx.push_100_ms_audio();
    }
    // Hypothesis arrives 150 ms later with `audio_end_time` = 300 ms -> t0 + 300
    // ms.
    fx.fast_forward_by(ms(150));
    fx.emit_audio_end("look here", true, ms(300));
    assert_eq!(fx.detected_events(), [ev(1, "here", t0 + ms(300))]);

    // `audio_end_time` past the total audio pushed is clamped to when the last
    // audio was pushed: no audio has come in since.
    fx.source()
        .emit_hypothesis("and there", true, Some(s(10)), Vec::new());
    assert_eq!(fx.detected_events().len(), 2);
    assert_eq!(fx.detected_events()[1], ev(2, "there", t0 + ms(500)));
}

#[test]
fn suppresses_callbacks_while_model_speaks() {
    let mut fx = Fixture::new();
    fx.create_default_monitor();
    fx.emit("look at this", false);
    assert_eq!(fx.detected_events().len(), 1);
    assert_eq!(fx.detected_events()[0].word, "this");

    // While the model speaks, the detector stays in sync with the open segment
    // so echoed words are not reported and already-reported words are not
    // duplicated when the user resumes the same segment.
    fx.monitor().on_speaker_changed(Speaker::Model);
    fx.emit("look at this echo here", false);
    assert_eq!(fx.detected_events().len(), 1);
    assert!(fx.retracted_ids().is_empty());

    fx.monitor().on_speaker_changed(Speaker::User);
    fx.emit("look at this echo here and that", true);
    assert!(fx.retracted_ids().is_empty());
    assert_eq!(fx.detected_events().len(), 2);
    assert_eq!(fx.detected_events()[1].word, "that");

    // Retractions triggered by revisions during model speech are also suppressed
    // so playback echo does not drop the user's cached snapshot.
    fx.emit("click this", false);
    assert_eq!(fx.detected_events().len(), 3);
    fx.monitor().on_speaker_changed(Speaker::Model);
    fx.emit("click something else", true);
    assert!(fx.retracted_ids().is_empty());
}

#[test]
fn segment_reset_clears_detector_and_audio_clock() {
    let mut fx = Fixture::new();
    fx.create_monitor("en-US", ms(400));
    for _ in 0..3 {
        fx.fast_forward_by(ms(100));
        fx.push_100_ms_audio();
    }
    fx.emit("look at this", false);
    assert_eq!(fx.detected_events().len(), 1);
    assert_eq!(fx.detected_events()[0].slot_id, 1);

    // Recognizer restarts mid-segment without a final result: the old slot is
    // not retracted, the next segment's "this" gets a fresh slot id, and the
    // audio clock restarts from the next pushed chunk.
    fx.source().emit_segment_reset();
    let t_restart = fx.now();
    fx.fast_forward_by(ms(100));
    fx.push_100_ms_audio();
    fx.fast_forward_by(ms(50));
    fx.source()
        .emit_hypothesis("look at this", true, Some(ms(80)), Vec::new());
    assert!(fx.retracted_ids().is_empty());
    assert_eq!(fx.detected_events().len(), 2);
    assert_eq!(fx.detected_events()[1], ev(2, "this", t_restart + ms(80)));
}

#[test]
#[should_panic(expected = "unsupported locale for deictic words")]
fn unsupported_locale_is_not_allowed() {
    let mut fx = Fixture::new();
    fx.create_monitor("fr-FR", ms(400));
}

#[test]
fn unavailable_source_detaches_tap() {
    let mut fx = Fixture::new();
    fx.create_default_monitor();
    assert!(fx.has_tap());
    fx.source().emit_unavailable();
    assert!(!fx.source().is_started());
    assert!(!fx.has_tap());
    assert_eq!(fx.source().stop_count(), 1);
}

#[test]
fn stop_detaches_tap_and_stops_source() {
    let mut fx = Fixture::new();
    fx.create_default_monitor();
    assert!(fx.has_tap());

    // Stop with audio pushed and a segment open. The word that was detected in
    // it is not retracted.
    fx.fast_forward_by(ms(100));
    fx.push_100_ms_audio();
    fx.emit("look at this", false);
    assert_eq!(fx.detected_events().len(), 1);
    fx.monitor().stop();
    assert!(!fx.source().is_started());
    assert!(!fx.has_tap());
    assert_eq!(fx.source().stop_count(), 1);
    assert!(fx.retracted_ids().is_empty());

    // Stopping again, as the destructor does, changes nothing.
    fx.monitor().stop();
    assert_eq!(fx.source().stop_count(), 1);
}

#[test]
fn word_callback_may_stop_or_destroy_monitor() {
    let mut fx = Fixture::new();
    fx.create_default_monitor();
    {
        let cell = Rc::clone(&fx.monitor);
        *fx.on_detected.borrow_mut() = Some(Rc::new(move || {
            if let Some(monitor) = cell.borrow().as_ref() {
                monitor.stop();
            }
        }));
    }
    fx.emit("compare this with that", false);
    assert_eq!(fx.detected_events().len(), 1);
    assert!(!fx.has_tap());
    fx.detected.borrow_mut().clear();

    fx.create_default_monitor();
    let source = fx.source();
    {
        let cell = Rc::clone(&fx.monitor);
        *fx.on_detected.borrow_mut() = Some(Rc::new(move || {
            let previous = cell.borrow_mut().take();
            drop(previous);
        }));
    }
    source.emit_hypothesis("compare this with that", false, None, Vec::new());
    assert_eq!(fx.detected_events().len(), 1);
    assert!(fx.monitor.borrow().is_none());
}

#[test]
fn records_words_detected_and_retracted_per_turn() {
    let mut fx = Fixture::new();
    let turn_histograms = fx.histograms.clone();
    fx.create_default_monitor();

    // Turn 1: the user speaks with no deictic words, and the model answers.
    fx.monitor().on_speaker_changed(Speaker::User);
    fx.emit("open a new tab", true);
    fx.monitor().on_speaker_changed(Speaker::Idle);
    fx.monitor().on_speaker_changed(Speaker::Model);
    fx.monitor().on_speaker_changed(Speaker::Idle);
    // A change of speaker does not end the turn by itself.
    assert_eq!(turn_histograms.total(WORDS_DETECTED), 0);
    fx.monitor().on_turn_ended();
    assert_eq!(turn_histograms.count(WORDS_DETECTED, 0), 1);
    assert_eq!(turn_histograms.count(WORDS_RETRACTED, 0), 1);

    // Turn 2: two words detected, one retracted. The user then interrupts the
    // model, which continues the turn, and says one more word.
    fx.monitor().on_speaker_changed(Speaker::User);
    fx.emit("look at this and that", false);
    fx.emit("look at this and the", true);
    fx.monitor().on_speaker_changed(Speaker::Model);
    // Echo while model speaks is not counted.
    fx.emit("this is a button", true);
    fx.monitor().on_speaker_changed(Speaker::User);
    fx.emit("click here", true);
    fx.monitor().on_speaker_changed(Speaker::Model);
    fx.monitor().on_speaker_changed(Speaker::Idle);
    assert_eq!(turn_histograms.total(WORDS_DETECTED), 1);
    fx.monitor().on_turn_ended();
    assert_eq!(turn_histograms.count(WORDS_DETECTED, 3), 1);
    assert_eq!(turn_histograms.count(WORDS_RETRACTED, 1), 1);

    // Turn 3: a word is heard before the user is reported to be speaking, then
    // the session stops mid-turn, which records the turn.
    fx.emit("and this one", false);
    fx.monitor().stop();
    assert_eq!(turn_histograms.count(WORDS_DETECTED, 1), 1);
    assert_eq!(turn_histograms.count(WORDS_RETRACTED, 0), 2);
    assert_eq!(turn_histograms.total(WORDS_DETECTED), 3);
    assert_eq!(turn_histograms.total(WORDS_RETRACTED), 3);
}

#[test]
fn skips_turn_word_metrics_without_active_user_turn_and_stops_once() {
    let mut fx = Fixture::new();
    let turn_histograms = fx.histograms.clone();

    // A session with no user turn (including a model greeting) records nothing.
    fx.create_default_monitor();
    fx.monitor().on_speaker_changed(Speaker::Model);
    fx.monitor().on_speaker_changed(Speaker::Idle);
    fx.monitor().on_turn_ended();
    fx.monitor().stop();
    assert_eq!(turn_histograms.total(WORDS_DETECTED), 0);

    // Turns after the recognizer becomes unavailable do not record synthetic
    // 0-word turns.
    fx.create_default_monitor();
    fx.source().emit_unavailable();
    fx.monitor().on_speaker_changed(Speaker::User);
    fx.monitor().on_speaker_changed(Speaker::Model);
    fx.monitor().on_speaker_changed(Speaker::Idle);
    fx.monitor().on_turn_ended();
    assert_eq!(turn_histograms.total(WORDS_DETECTED), 0);

    // Stopping synchronously inside a word callback records only the words
    // reported up to that point, and does not double-flush on destruction.
    fx.create_default_monitor();
    {
        let cell = Rc::clone(&fx.monitor);
        *fx.on_detected.borrow_mut() = Some(Rc::new(move || {
            if let Some(monitor) = cell.borrow().as_ref() {
                monitor.stop();
            }
        }));
    }
    fx.emit("compare this with that", false);
    fx.source = None;
    let previous = fx.monitor.borrow_mut().take();
    drop(previous);
    assert_eq!(turn_histograms.total(WORDS_DETECTED), 1);
    assert_eq!(turn_histograms.count(WORDS_DETECTED, 1), 1);
}

#[test]
fn uses_per_word_timings_for_contractions_and_refines_on_final() {
    let mut fx = Fixture::new();
    fx.create_monitor("en-US", ms(400));
    let t0 = fx.now();
    for _ in 0..10 {
        fx.fast_forward_by(ms(100));
        fx.push_100_ms_audio();
    }
    // Partial arrives with only segment-level audio_end_time (end of "button").
    fx.emit_timed("click this button", false, Some(ms(900)), Vec::new());
    assert_eq!(fx.detected_events(), [ev(1, "this", t0 + ms(900))]);
    assert!(fx.updated_events().is_empty());

    // Final delivers per-word timings and inserts a prefix word so "this"
    // shifts from token 1 to token 2 ("please click this button"), refining its
    // time to 300 + min(75, 105) = 375ms.
    fx.emit_timed(
        "please click this button",
        true,
        Some(ms(900)),
        vec![
            wt("please", 50, 150),
            wt("click", 150, 300),
            wt("this", 300, 510),
            wt("button", 510, 900),
        ],
    );
    assert_eq!(fx.updated_events(), [ev(1, "this", t0 + ms(375))]);
    assert_eq!(fx.detected_events(), [ev(1, "this", t0 + ms(900))]);
    assert!(fx.retracted_ids().is_empty());

    // Next segment with a contraction: "that's" tokenizes to ["that", "s"] and
    // still maps to its exact per-word timing [510ms, 590ms] -> anchor 550ms.
    fx.emit_timed(
        "click that's button",
        true,
        Some(ms(950)),
        vec![
            wt("click", 150, 510),
            wt("that's", 510, 590),
            wt("button", 590, 950),
        ],
    );
    assert_eq!(
        fx.detected_events(),
        [ev(1, "this", t0 + ms(900)), ev(2, "that", t0 + ms(550))]
    );
}

#[test]
fn word_time_update_callback_may_stop_monitor() {
    let mut fx = Fixture::new();
    fx.create_default_monitor();
    let t0 = fx.now();
    for _ in 0..6 {
        fx.fast_forward_by(ms(100));
        fx.push_100_ms_audio();
    }
    fx.emit_audio_end("this and that", false, ms(500));
    assert_eq!(fx.detected_events().len(), 2);

    {
        let cell = Rc::clone(&fx.monitor);
        *fx.on_updated.borrow_mut() = Some(Rc::new(move || {
            if let Some(monitor) = cell.borrow().as_ref() {
                monitor.stop();
            }
        }));
    }
    fx.emit_timed(
        "this and that",
        true,
        Some(ms(550)),
        vec![
            wt("this", 100, 200),
            wt("and", 200, 300),
            wt("that", 300, 500),
        ],
    );
    assert_eq!(fx.updated_events().len(), 1);
    assert_eq!(fx.updated_events()[0], ev(1, "this", t0 + ms(150)));
    assert!(!fx.has_tap());
}

#[test]
fn resyncs_mismatched_parts_without_misaligning_repeated_deictic_words() {
    let mut fx = Fixture::new();
    fx.create_monitor("en-US", ms(400));
    let t0 = fx.now();
    for _ in 0..10 {
        fx.fast_forward_by(ms(100));
        fx.push_100_ms_audio();
    }

    // Case 1: Extra token ("uh") in formatted hypothesis resyncs onto the
    // following multi-token run ("this button"), aligning "this" to [300, 500].
    fx.emit_audio_end("click this button", false, ms(900));
    assert_eq!(fx.detected_events().len(), 1);
    fx.emit_timed(
        "click uh this button",
        true,
        Some(ms(900)),
        vec![
            wt("click", 100, 300),
            wt("this", 300, 500),
            wt("button", 500, 900),
        ],
    );
    assert_eq!(fx.updated_events(), [ev(1, "this", t0 + ms(375))]);
    fx.updated.borrow_mut().clear();

    // Case 2: Repeated word ("look at this and this one") when SODA omits the
    // first "this" ([look, at, and, this, one]). Lookahead must align the second
    // "this" with [600, 700] (-> 650ms) and leave the first "this" unaligned so
    // it keeps its fallback timing instead of stealing the second copy's time.
    fx.emit_audio_end("look at this and this one", false, ms(900));
    assert_eq!(fx.detected_events().len(), 3);
    fx.emit_timed(
        "look at this and this one",
        true,
        Some(ms(950)),
        vec![
            wt("look", 100, 200),
            wt("at", 200, 300),
            wt("and", 300, 600),
            wt("this", 600, 700),
            wt("one", 700, 950),
        ],
    );
    assert_eq!(fx.updated_events(), [ev(3, "this", t0 + ms(650))]);
}
