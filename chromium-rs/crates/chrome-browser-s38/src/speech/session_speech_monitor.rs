// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/speech/session_speech_monitor.{h,cc}`.
//!
//! The C++ class listens to the audio capture tap of a `ttc::Conversation`,
//! pushes the audio into a `SpeechSource`, and reports the deictic words of each
//! hypothesis. Here the monitor keeps its state in an `Rc<RefCell<Inner>>`. The
//! callbacks that it gives to the source and to the conversation hold a `Weak`
//! to that state, so a callback that arrives after the monitor is gone does
//! nothing, as a `WeakPtr` does in C++.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chrome_browser_s18::ttc_core_speech_source::{
    Hypothesis, HypothesisCallback, SegmentResetCallback, SpeechSource, UnavailableCallback,
    WordTiming,
};
use chrome_browser_s18::ttc_core_states::Speaker;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use media_base_s1::audio_parameters::AudioParameters;
use media_base_s5::audio_timestamp_helper::AudioTimestampHelper;

use super::deictic_word_detector::{DeicticWordDetector, Update};

/// `kMaxWordAnchorLead`.
const K_MAX_WORD_ANCHOR_LEAD: TimeDelta = TimeDelta::from_millis(75);

/// Name of the histogram of the deictic words detected in each user turn.
const WORDS_DETECTED_PER_TURN: &str = "Ttc.GetPointer.Speech.WordsDetectedPerTurn";
/// Name of the histogram of the deictic words retracted in each user turn.
const WORDS_RETRACTED_PER_TURN: &str = "Ttc.GetPointer.Speech.WordsRetractedPerTurn";

/// `base::RepeatingCallback<void(uint64_t slot_id, std::string_view word,
/// base::TimeTicks time)>`.
pub type WordDetectedCallback = Rc<dyn Fn(u64, &str, TimeTicks)>;
/// `base::RepeatingCallback<void(uint64_t slot_id)>`.
pub type WordRetractedCallback = Rc<dyn Fn(u64)>;
/// `SessionSpeechMonitor::WordTimeUpdatedCallback`.
pub type WordTimeUpdatedCallback = WordDetectedCallback;
/// `ttc::Conversation::AudioCaptureTapCallback`.
pub type AudioCaptureTapCallback = Rc<dyn Fn(&[i16], &AudioParameters)>;

/// The part of `ttc::Conversation` that the monitor uses. The class itself has
/// no port in this tree: `components/ttc/app/public/conversation.h` is not
/// ported yet.
pub trait Conversation {
    /// `Conversation::SetAudioCaptureTap`. `None` clears the tap.
    fn set_audio_capture_tap(&mut self, tap: Option<AudioCaptureTapCallback>);
}

/// The arguments of `SessionSpeechMonitor`'s constructor other than the
/// conversation and the source.
pub struct SessionSpeechMonitorConfig {
    /// A BCP-47 tag. Its language must be one that `DeicticWordDetector`
    /// supports.
    pub locale: String,
    /// Subtracted from arrival time when the source does not report audio timing.
    pub speech_lag: TimeDelta,
    /// The clock of `TimeTicks::Now()` in the C++ code.
    pub clock: Rc<dyn Clock>,
    /// Receives the `UmaHistogram` samples of the per-turn word counts.
    pub histograms: Histograms,
    pub on_word_detected: WordDetectedCallback,
    pub on_word_retracted: WordRetractedCallback,
    /// `None` means `base::DoNothing()`.
    pub on_word_time_updated: Option<WordTimeUpdatedCallback>,
}

/// The state that the callbacks share with the monitor.
struct Inner {
    conversation: Rc<RefCell<dyn Conversation>>,
    /// Taken out only while a method of the source runs, so that a callback that
    /// stops the monitor can still reach it. `None` while such a call is under way.
    source: Option<Box<dyn SpeechSource>>,
    speech_lag: TimeDelta,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    detector: DeicticWordDetector,
    on_word_detected: WordDetectedCallback,
    on_word_retracted: WordRetractedCallback,
    on_word_time_updated: WordTimeUpdatedCallback,
    /// False once stopped.
    active: bool,
    speaker: Speaker,
    /// Whether the user has spoken, or a word was heard, since the last turn
    /// ended. The counts below are recorded only for such a turn.
    in_turn: bool,
    words_detected_in_turn: i64,
    words_retracted_in_turn: i64,
    total_audio_pushed: TimeDelta,
    last_audio_push_time: TimeTicks,
}

/// `SessionSpeechMonitor`.
pub struct SessionSpeechMonitor {
    inner: Rc<RefCell<Inner>>,
}

/// `TimingToken`: a token of the word timings of a source.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TimingToken {
    text: String,
    timing_index: usize,
}

/// `FindResyncOffsets`: the offsets `(dh, dt)` by which the hypothesis and the
/// timings move forward to re-align, or `None` when there is no clear match.
fn find_resync_offsets(
    hyp_tokens: &[String],
    h: usize,
    timing_tokens: &[TimingToken],
    t: usize,
) -> Option<(usize, usize)> {
    const K_MAX_LOOKAHEAD: usize = 3;
    let hyp_limit = hyp_tokens.len().min(h + K_MAX_LOOKAHEAD + 1);
    let timing_limit = timing_tokens.len().min(t + K_MAX_LOOKAHEAD + 1);

    let mut best_dh = 0;
    let mut best_dt = 0;
    let mut best_run = 0;
    let mut best_skip = K_MAX_LOOKAHEAD + 1;
    let mut tied = false;
    for total_skip in 1..=K_MAX_LOOKAHEAD {
        for dh in 0..=total_skip {
            let dt = total_skip - dh;
            let hyp_at = hyp_tokens.get(h + dh);
            let timing_at = timing_tokens.get(t + dt);
            let (Some(hyp_token), Some(timing_token)) = (hyp_at, timing_at) else {
                continue;
            };
            if hyp_token != &timing_token.text {
                continue;
            }
            let mut run = 0;
            while let (Some(hyp_token), Some(timing_token)) = (
                hyp_tokens.get(h + dh + run),
                timing_tokens.get(t + dt + run),
            ) {
                if hyp_token != &timing_token.text {
                    break;
                }
                run += 1;
            }
            if run > best_run || (run == best_run && total_skip < best_skip) {
                best_dh = dh;
                best_dt = dt;
                best_run = run;
                best_skip = total_skip;
                tied = false;
            } else if run == best_run && total_skip == best_skip {
                tied = true;
            }
        }
    }
    if best_run == 0 || tied {
        return None;
    }
    if best_run == 1 {
        let token = hyp_tokens.get(h + best_dh)?;
        let hyp_matches = (h..hyp_limit)
            .filter(|&i| hyp_tokens.get(i) == Some(token))
            .count();
        let timing_matches = (t..timing_limit)
            .filter(|&i| {
                timing_tokens
                    .get(i)
                    .is_some_and(|timing| &timing.text == token)
            })
            .count();
        if hyp_matches > 1 || timing_matches > 1 {
            return None;
        }
    }
    Some((best_dh, best_dt))
}

/// `MapTokensToWordTimings`: for each token of `hypothesis_text`, the index of
/// the word timing that it matches, if any.
fn map_tokens_to_word_timings(
    hypothesis_text: &str,
    word_timings: &[WordTiming],
) -> Vec<Option<usize>> {
    if word_timings.is_empty() {
        return Vec::new();
    }
    let hyp_tokens = DeicticWordDetector::tokenize(hypothesis_text);
    let mut result = vec![None; hyp_tokens.len()];
    if hyp_tokens.is_empty() {
        return result;
    }
    let mut timing_tokens = Vec::with_capacity(word_timings.len());
    for (timing_index, timing) in word_timings.iter().enumerate() {
        for text in DeicticWordDetector::tokenize(&timing.text) {
            timing_tokens.push(TimingToken { text, timing_index });
        }
    }

    let mut h = 0;
    let mut t = 0;
    while h < hyp_tokens.len() && t < timing_tokens.len() {
        if hyp_tokens[h] == timing_tokens[t].text {
            if let Some(slot) = result.get_mut(h) {
                *slot = Some(timing_tokens[t].timing_index);
            }
            h += 1;
            t += 1;
            continue;
        }
        if let Some((dh, dt)) = find_resync_offsets(&hyp_tokens, h, &timing_tokens, t) {
            h += dh;
            t += dt;
        } else {
            h += 1;
            t += 1;
        }
    }
    result
}

/// `WordAnchorAudioTime`: the audio time that a word is anchored to.
fn word_anchor_audio_time(timing: &WordTiming) -> TimeDelta {
    let end = timing.audio_start_time.max(timing.audio_end_time);
    let duration = end - timing.audio_start_time;
    let half = TimeDelta::from_micros(duration.in_micros() / 2);
    timing.audio_start_time + K_MAX_WORD_ANCHOR_LEAD.min(half)
}

/// `AudioTimeToTimeTicks`: the tick at which the audio at `audio_time` was
/// captured, given the audio pushed so far and when the last chunk arrived.
fn audio_time_to_time_ticks(
    audio_time: TimeDelta,
    total_audio_pushed: TimeDelta,
    last_audio_push_time: TimeTicks,
) -> TimeTicks {
    let lookback = (total_audio_pushed - audio_time).max(TimeDelta::ZERO);
    last_audio_push_time - lookback
}

/// `SessionSpeechMonitor::OnTurnEnded`.
fn end_turn(inner: &mut Inner) {
    if !inner.in_turn {
        return;
    }
    inner
        .histograms
        .record(WORDS_DETECTED_PER_TURN, inner.words_detected_in_turn);
    inner
        .histograms
        .record(WORDS_RETRACTED_PER_TURN, inner.words_retracted_in_turn);
    inner.in_turn = false;
    inner.words_detected_in_turn = 0;
    inner.words_retracted_in_turn = 0;
}

fn is_active(inner: &Rc<RefCell<Inner>>) -> bool {
    inner.borrow().active
}

/// Puts `source` back after a call on it. A monitor that was stopped while the
/// call ran has not stopped the source, since it had been taken out, so it is
/// stopped here.
fn return_source(inner: &Rc<RefCell<Inner>>, source: Box<dyn SpeechSource>) {
    let stop_now = {
        let mut state = inner.borrow_mut();
        if state.active {
            state.source = Some(source);
            None
        } else {
            Some(source)
        }
    };
    if let Some(mut source) = stop_now {
        source.stop();
        inner.borrow_mut().source = Some(source);
    }
}

/// `SessionSpeechMonitor::Stop`.
fn stop(inner: &Rc<RefCell<Inner>>) {
    let (source, conversation) = {
        let mut state = inner.borrow_mut();
        if !state.active {
            return;
        }
        state.active = false;
        // The counts of a turn that is under way are recorded now.
        end_turn(&mut state);
        (state.source.take(), Rc::clone(&state.conversation))
    };
    conversation.borrow_mut().set_audio_capture_tap(None);
    if let Some(mut source) = source {
        source.stop();
        inner.borrow_mut().source = Some(source);
    }
}

/// `SessionSpeechMonitor::OnCapturedAudio`.
fn on_captured_audio(inner: &Rc<RefCell<Inner>>, pcm_data: &[i16], params: &AudioParameters) {
    let source = {
        let mut state = inner.borrow_mut();
        // Stop() clears the tap, so no audio arrives while inactive.
        assert!(state.active, "audio arrived after the monitor stopped");
        if pcm_data.is_empty() {
            return;
        }
        assert!(params.is_valid(), "invalid audio parameters");
        let channels = usize::try_from(params.channels()).unwrap_or(0);
        assert!(
            channels > 0 && pcm_data.len().is_multiple_of(channels),
            "PCM data is not a whole number of frames"
        );
        let frames = pcm_data.len() / channels;
        state.total_audio_pushed += AudioTimestampHelper::frames_to_time(
            i64::try_from(frames).unwrap_or(i64::MAX),
            f64::from(params.sample_rate()),
        );
        state.last_audio_push_time = state.clock.now_ticks();
        state.source.take()
    };
    if let Some(mut source) = source {
        source.push_audio_chunk(pcm_data, params);
        return_source(inner, source);
    }
}

/// `SessionSpeechMonitor::OnSegmentReset`.
fn on_segment_reset(inner: &Rc<RefCell<Inner>>) {
    let mut state = inner.borrow_mut();
    assert!(state.active, "segment reset after the monitor stopped");
    state.detector.reset();
    state.total_audio_pushed = TimeDelta::ZERO;
    state.last_audio_push_time = TimeTicks::default();
}

/// The time of the word at `token_index` of `hypothesis`, refined by its audio
/// timing, if the hypothesis has timings for it.
fn resolve_token_time(
    inner: &Rc<RefCell<Inner>>,
    token_timings: &[Option<usize>],
    hypothesis: &Hypothesis<'_>,
    token_index: usize,
) -> Option<TimeTicks> {
    let timing_index = token_timings.get(token_index).copied().flatten()?;
    let timing = hypothesis.word_timings.get(timing_index)?;
    let state = inner.borrow();
    Some(audio_time_to_time_ticks(
        word_anchor_audio_time(timing),
        state.total_audio_pushed,
        state.last_audio_push_time,
    ))
}

/// `SessionSpeechMonitor::OnHypothesis`.
fn on_hypothesis(inner: &Rc<RefCell<Inner>>, hypothesis: &Hypothesis<'_>) {
    let update: Update = {
        let mut state = inner.borrow_mut();
        assert!(state.active, "hypothesis after the monitor stopped");
        state
            .detector
            .process_hypothesis(hypothesis.text, hypothesis.is_final)
    };

    // Suppress both detections and retractions while the model speaks so
    // playback echo revisions do not alter the turn's cached snapshots (which
    // are cleared when the model turn completes).
    let has_audio_clock = {
        let mut state = inner.borrow_mut();
        if state.speaker == Speaker::Model {
            return;
        }
        // The server's report that the user is speaking can arrive after the
        // recognizer has heard a word, so on_speaker_changed() may not have opened
        // the turn yet. A word opens it too; otherwise it would not be counted.
        if !update.retracted_slot_ids.is_empty() || !update.detected.is_empty() {
            state.in_turn = true;
        }
        !state.last_audio_push_time.is_null()
    };

    // A word callback may stop or destroy this monitor, e.g. by ending the
    // session. Nothing more is reported after that.
    for &slot_id in &update.retracted_slot_ids {
        let callback = {
            let mut state = inner.borrow_mut();
            state.words_retracted_in_turn += 1;
            Rc::clone(&state.on_word_retracted)
        };
        callback(slot_id);
        if !is_active(inner) {
            return;
        }
    }

    let has_word_timings = has_audio_clock && !hypothesis.word_timings.is_empty();
    if update.detected.is_empty() && (!has_word_timings || update.surviving.is_empty()) {
        return;
    }
    let token_timings = if has_word_timings {
        map_tokens_to_word_timings(hypothesis.text, &hypothesis.word_timings)
    } else {
        Vec::new()
    };

    if has_word_timings {
        for slot in &update.surviving {
            let Some(refined_time) =
                resolve_token_time(inner, &token_timings, hypothesis, slot.token_index)
            else {
                continue;
            };
            let callback = Rc::clone(&inner.borrow().on_word_time_updated);
            callback(slot.slot_id, &slot.word, refined_time);
            if !is_active(inner) {
                return;
            }
        }
    }

    if update.detected.is_empty() {
        return;
    }
    let fallback_word_time = {
        let state = inner.borrow();
        match hypothesis.audio_end_time {
            Some(audio_end_time) if has_audio_clock => audio_time_to_time_ticks(
                audio_end_time,
                state.total_audio_pushed,
                state.last_audio_push_time,
            ),
            _ => state.clock.now_ticks() - state.speech_lag,
        }
    };
    for detection in &update.detected {
        let callback = {
            let mut state = inner.borrow_mut();
            state.words_detected_in_turn += 1;
            Rc::clone(&state.on_word_detected)
        };
        let word_time =
            resolve_token_time(inner, &token_timings, hypothesis, detection.token_index)
                .unwrap_or(fallback_word_time);
        callback(detection.slot_id, &detection.word, word_time);
        if !is_active(inner) {
            return;
        }
    }
}

impl SessionSpeechMonitor {
    /// Starts `source` for `config.locale` and attaches to `conversation`'s audio
    /// capture tap. `conversation` must outlive this monitor. `config.locale`'s
    /// language must be one that `DeicticWordDetector` supports (see
    /// `DeicticWordDetector::is_language_supported()`). The word callbacks may stop
    /// or destroy the monitor.
    ///
    /// # Panics
    ///
    /// Panics if the language of `config.locale` is not supported (a C++ `CHECK`).
    pub fn new(
        conversation: Rc<RefCell<dyn Conversation>>,
        mut source: Box<dyn SpeechSource>,
        config: SessionSpeechMonitorConfig,
    ) -> Self {
        assert!(
            DeicticWordDetector::is_language_supported(&config.locale),
            "unsupported locale for deictic words: {}",
            config.locale
        );
        let inner = Rc::new(RefCell::new(Inner {
            conversation: Rc::clone(&conversation),
            source: None,
            speech_lag: config.speech_lag,
            clock: config.clock,
            histograms: config.histograms,
            detector: DeicticWordDetector::new(&config.locale),
            on_word_detected: config.on_word_detected,
            on_word_retracted: config.on_word_retracted,
            on_word_time_updated: config
                .on_word_time_updated
                .unwrap_or_else(|| Rc::new(|_, _, _| {})),
            active: true,
            speaker: Speaker::Idle,
            in_turn: false,
            words_detected_in_turn: 0,
            words_retracted_in_turn: 0,
            total_audio_pushed: TimeDelta::ZERO,
            last_audio_push_time: TimeTicks::default(),
        }));

        // The callbacks hold a `Weak`: the source is owned by `inner`, and the
        // source is stopped in `stop()`, which the destructor calls.
        let weak: Weak<RefCell<Inner>> = Rc::downgrade(&inner);
        let on_hypothesis_callback: HypothesisCallback = {
            let weak = weak.clone();
            Box::new(move |hypothesis: &Hypothesis<'_>| {
                if let Some(inner) = weak.upgrade() {
                    on_hypothesis(&inner, hypothesis);
                }
            })
        };
        let on_segment_reset_callback: SegmentResetCallback = {
            let weak = weak.clone();
            Box::new(move || {
                if let Some(inner) = weak.upgrade() {
                    on_segment_reset(&inner);
                }
            })
        };
        let on_unavailable_callback: UnavailableCallback = {
            let weak = weak.clone();
            Box::new(move || {
                if let Some(inner) = weak.upgrade() {
                    stop(&inner);
                }
            })
        };
        // The source runs no callback from inside `start()`, so none runs before
        // this constructor returns.
        source.start(
            &config.locale,
            on_hypothesis_callback,
            on_segment_reset_callback,
            on_unavailable_callback,
        );
        inner.borrow_mut().source = Some(source);
        assert!(
            inner.borrow().active,
            "the source stopped the monitor in start()"
        );

        let tap: AudioCaptureTapCallback = {
            let weak = weak.clone();
            Rc::new(move |pcm_data: &[i16], params: &AudioParameters| {
                if let Some(inner) = weak.upgrade() {
                    on_captured_audio(&inner, pcm_data, params);
                }
            })
        };
        conversation.borrow_mut().set_audio_capture_tap(Some(tap));
        Self { inner }
    }

    /// Stops the source and detaches from the audio capture tap. Also runs when
    /// the source reports that it is unavailable. Does nothing if already stopped.
    pub fn stop(&self) {
        stop(&self.inner);
    }

    /// Updates the current speaker. Hypotheses arriving while the model speaks
    /// still advance the detector to stay in sync with the active segment, but
    /// do not fire word callbacks.
    pub fn on_speaker_changed(&self, speaker: Speaker) {
        let mut state = self.inner.borrow_mut();
        if !state.active {
            return;
        }
        state.speaker = speaker;
        if speaker == Speaker::User {
            state.in_turn = true;
        }
    }

    /// Tells the monitor that the user's turn has ended: the model has finished
    /// its answer to it. Records how many words were detected and retracted
    /// during the turn, if the user spoke in it. A turn that the user continues
    /// by interrupting the model does not end until the model finishes.
    pub fn on_turn_ended(&self) {
        end_turn(&mut self.inner.borrow_mut());
    }
}

impl Drop for SessionSpeechMonitor {
    fn drop(&mut self) {
        stop(&self.inner);
    }
}
