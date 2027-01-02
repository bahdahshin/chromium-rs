// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/speech/speech_source.h`.
//!
//! `SpeechSource` is an interface: the recognizers that implement it are in
//! other files.

use chromium_base::time::TimeDelta;
use media_base_s1::audio_parameters::AudioParameters;

/// `ttc::SpeechSource::WordTiming`: word-level audio timing within a
/// hypothesis segment.
#[derive(Clone, Debug, PartialEq)]
pub struct WordTiming {
    pub text: String,
    pub audio_start_time: TimeDelta,
    pub audio_end_time: TimeDelta,
}

/// `ttc::SpeechSource::Hypothesis`: the current hypothesis for the active speech
/// segment. It is passed synchronously to the hypothesis callback, and `text`
/// is only valid for the duration of the call.
#[derive(Clone, Debug, PartialEq)]
pub struct Hypothesis<'a> {
    /// The current UTF-8 transcript for the active segment.
    pub text: &'a str,
    /// True when the segment is finalized and the next hypothesis begins a new
    /// segment.
    pub is_final: bool,
    /// The cumulative duration of PCM audio pushed through
    /// `push_audio_chunk()` that corresponds to the end of `text`, if the source
    /// reports audio timing. `None` when the source does not report it.
    pub audio_end_time: Option<TimeDelta>,
    /// Optional per-word audio timing entries aligned with `text`. Empty when
    /// the source only reports segment-level timing or no word timing.
    pub word_timings: Vec<WordTiming>,
}

/// `ttc::SpeechSource::HypothesisCallback`.
pub type HypothesisCallback = Box<dyn FnMut(&Hypothesis<'_>)>;

/// `ttc::SpeechSource::SegmentResetCallback`.
pub type SegmentResetCallback = Box<dyn FnMut()>;

/// `ttc::SpeechSource::UnavailableCallback`.
pub type UnavailableCallback = Box<dyn FnOnce()>;

/// `ttc::SpeechSource`.
pub trait SpeechSource {
    /// Starts recognition for `locale`, a non-empty BCP-47 tag such as
    /// `"en-US"`. Runs `on_hypothesis` as partial and final results arrive,
    /// `on_segment_reset` if the recognizer restarts or drops the current
    /// unsettled segment without a final hypothesis, or `on_unavailable` if
    /// recognition cannot start or permanently stops. Callers call `stop()`
    /// before they call `start()` again. Never runs a callback synchronously
    /// from `start()`.
    fn start(
        &mut self,
        locale: &str,
        on_hypothesis: HypothesisCallback,
        on_segment_reset: SegmentResetCallback,
        on_unavailable: UnavailableCallback,
    );

    /// Stops recognition and clears the callbacks. Idempotent, and safe to call
    /// from any callback.
    fn stop(&mut self);

    /// Feeds a captured signed 16-bit PCM chunk to the recognizer. Calls while
    /// stopped do nothing.
    fn push_audio_chunk(&mut self, pcm_data: &[i16], params: &AudioParameters);
}
