// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/tts_utterance.h`, and of
//! `IsFinalTtsEventType` and `UtteranceContinuousParameters()` from
//! `content/browser/speech/tts_utterance_impl.cc`, which are short.
//!
//! An utterance is one text to speak, with its options. The implementation,
//! `TtsUtteranceImpl`, is in `content/browser/speech`, which is not in this
//! slice.
//!
//! Differences from the C++:
//!
//! - Text, voice names, languages and engine IDs are `&str`/`String`: the
//!   text-to-speech API takes valid UTF-8 only.
//! - `base::DictValue` is [`chromium_base::value::Dict`], and
//!   `base::flat_set` is `BTreeSet`.
//! - The utterance's `WebContents` and `BrowserContext` are associated types.
//! - The static `Create` functions are associated functions, which return
//!   `Box<Self>`.

use chromium_base::value::Dict;
use std::collections::BTreeSet;
use url_s2::gurl::GURL;

/// `blink::mojom::kSpeechSynthesisDoublePrefNotSet`, from
/// `third_party/blink/public/mojom/speech/speech_synthesis.mojom`. The
/// generated module is not in `chromium-mojom`.
pub const SPEECH_SYNTHESIS_DOUBLE_PREF_NOT_SET: f64 = -1.0;

/// `TtsEventType`: an event that the speech engine reports about an utterance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TtsEventType {
    /// `TTS_EVENT_START`.
    Start,
    /// `TTS_EVENT_END`.
    End,
    /// `TTS_EVENT_WORD`.
    Word,
    /// `TTS_EVENT_SENTENCE`.
    Sentence,
    /// `TTS_EVENT_MARKER`.
    Marker,
    /// `TTS_EVENT_INTERRUPTED`.
    Interrupted,
    /// `TTS_EVENT_CANCELLED`.
    Cancelled,
    /// `TTS_EVENT_ERROR`.
    Error,
    /// `TTS_EVENT_PAUSE`.
    Pause,
    /// `TTS_EVENT_RESUME`.
    Resume,
}

/// `IsFinalTtsEventType`: whether the event means that the utterance is
/// finished, and can be destroyed.
pub fn is_final_tts_event_type(event_type: TtsEventType) -> bool {
    matches!(
        event_type,
        TtsEventType::End
            | TtsEventType::Interrupted
            | TtsEventType::Cancelled
            | TtsEventType::Error
    )
}

/// `UtteranceContinuousParameters`: the rate, pitch and volume of an
/// utterance. The default is "not set" for each, as in the C++ constructor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UtteranceContinuousParameters {
    /// The rate.
    pub rate: f64,
    /// The pitch.
    pub pitch: f64,
    /// The volume.
    pub volume: f64,
}

impl Default for UtteranceContinuousParameters {
    fn default() -> Self {
        Self {
            rate: SPEECH_SYNTHESIS_DOUBLE_PREF_NOT_SET,
            pitch: SPEECH_SYNTHESIS_DOUBLE_PREF_NOT_SET,
            volume: SPEECH_SYNTHESIS_DOUBLE_PREF_NOT_SET,
        }
    }
}

/// `UtteranceEventDelegate`: receives the events of an utterance `U`. The
/// C++ `TtsUtterance*` argument is `&U`.
pub trait UtteranceEventDelegate<U: ?Sized> {
    /// `OnTtsEvent`. `char_index` and `length` are -1 when they are not
    /// available for `event_type`.
    fn on_tts_event(
        &self,
        utterance: &U,
        event_type: TtsEventType,
        char_index: i32,
        length: i32,
        error_message: &str,
    );
}

/// `content::TtsUtterance`: one utterance.
pub trait TtsUtterance {
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `content::BrowserContext`.
    type BrowserContext: ?Sized;

    /// `Create(WebContents*)`. Prefer this one when a `WebContents` exists.
    fn create_for_web_contents(web_contents: &Self::WebContents) -> Box<Self>
    where
        Self: Sized;

    /// `Create(BrowserContext*, bool should_always_be_spoken)`.
    fn create_for_browser_context(
        browser_context: &Self::BrowserContext,
        should_always_be_spoken: bool,
    ) -> Box<Self>
    where
        Self: Sized;

    /// `Create()`: an utterance with no context.
    fn create() -> Box<Self>
    where
        Self: Sized;

    /// `OnTtsEvent`: sends an event to the delegate. `END` and `ERROR` end the
    /// utterance. A `char_index` of -1 keeps the last good value, and a `length`
    /// of -1 is passed on as unknown.
    fn on_tts_event(
        &self,
        event_type: TtsEventType,
        char_index: i32,
        length: i32,
        error_message: &str,
    );

    /// `Finish`: finishes the utterance without an event to the delegate.
    fn finish(&self);

    /// `SetText`.
    fn set_text(&self, text: &str);

    /// `GetText`.
    fn get_text(&self) -> &str;

    /// `SetOptions`.
    fn set_options(&self, options: Dict);

    /// `GetOptions`: the options. Empty until `set_options` is called, as the
    /// C++ dictionary is default-constructed.
    fn get_options(&self) -> &Dict;

    /// `SetSrcId`.
    fn set_src_id(&self, src_id: i32);

    /// `GetSrcId`.
    fn get_src_id(&self) -> i32;

    /// `SetSrcUrl`.
    fn set_src_url(&self, src_url: &GURL);

    /// `GetSrcUrl`.
    fn get_src_url(&self) -> &GURL;

    /// `SetVoiceName`.
    fn set_voice_name(&self, voice_name: &str);

    /// `GetVoiceName`.
    fn get_voice_name(&self) -> &str;

    /// `SetLang`.
    fn set_lang(&self, lang: &str);

    /// `GetLang`.
    fn get_lang(&self) -> &str;

    /// `SetContinuousParameters`.
    fn set_continuous_parameters(&self, rate: f64, pitch: f64, volume: f64);

    /// `GetContinuousParameters`.
    fn get_continuous_parameters(&self) -> &UtteranceContinuousParameters;

    /// `SetShouldClearQueue`: whether the queue is cleared before this
    /// utterance is processed.
    fn set_should_clear_queue(&self, value: bool);

    /// `GetShouldClearQueue`.
    fn get_should_clear_queue(&self) -> bool;

    /// `SetRequiredEventTypes`.
    fn set_required_event_types(&self, types: &BTreeSet<TtsEventType>);

    /// `GetRequiredEventTypes`.
    fn get_required_event_types(&self) -> &BTreeSet<TtsEventType>;

    /// `SetDesiredEventTypes`.
    fn set_desired_event_types(&self, types: &BTreeSet<TtsEventType>);

    /// `GetDesiredEventTypes`.
    fn get_desired_event_types(&self) -> &BTreeSet<TtsEventType>;

    /// `SetEngineId`.
    fn set_engine_id(&self, engine_id: &str);

    /// `GetEngineId`.
    fn get_engine_id(&self) -> &str;

    /// `SetEventDelegate`: the delegate of the utterance's events. `None`
    /// removes it.
    fn set_event_delegate(&self, event_delegate: Option<Box<dyn UtteranceEventDelegate<Self>>>);

    /// `GetEventDelegate`.
    fn get_event_delegate(&self) -> Option<&dyn UtteranceEventDelegate<Self>>;

    /// `GetBrowserContext`: `None` after [`TtsUtterance::clear_browser_context`].
    fn get_browser_context(&self) -> Option<&Self::BrowserContext>;

    /// `ClearBrowserContext`.
    fn clear_browser_context(&self);

    /// `GetId`: the ID of the utterance.
    fn get_id(&self) -> i32;

    /// `IsFinished`.
    fn is_finished(&self) -> bool;

    /// `GetWebContents`: `None` when the utterance has no `WebContents`.
    fn get_web_contents(&self) -> Option<&Self::WebContents>;

    /// `ShouldAlwaysBeSpoken`: an utterance that is valid when it is processed
    /// from the queue, so it is spoken.
    fn should_always_be_spoken(&self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn final_events_end_the_utterance() {
        for event in [
            TtsEventType::End,
            TtsEventType::Interrupted,
            TtsEventType::Cancelled,
            TtsEventType::Error,
        ] {
            assert!(is_final_tts_event_type(event), "{event:?}");
        }
        for event in [
            TtsEventType::Start,
            TtsEventType::Word,
            TtsEventType::Sentence,
            TtsEventType::Marker,
            TtsEventType::Pause,
            TtsEventType::Resume,
        ] {
            assert!(!is_final_tts_event_type(event), "{event:?}");
        }
    }

    #[test]
    fn continuous_parameters_default_to_not_set() {
        let parameters = UtteranceContinuousParameters::default();
        assert_eq!(parameters.rate, -1.0);
        assert_eq!(parameters.pitch, -1.0);
        assert_eq!(parameters.volume, -1.0);
    }

    #[test]
    fn event_types_order_as_in_the_enum() {
        let set: BTreeSet<TtsEventType> = [
            TtsEventType::Resume,
            TtsEventType::Start,
            TtsEventType::Word,
        ]
        .into_iter()
        .collect();
        let ordered: Vec<TtsEventType> = set.into_iter().collect();
        assert_eq!(
            ordered,
            vec![
                TtsEventType::Start,
                TtsEventType::Word,
                TtsEventType::Resume
            ]
        );
    }
}
