// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/tts_platform.h`.
//!
//! The header is an interface, so the C++ class becomes the trait
//! [`TtsPlatform`]. Its implementations are in the platform crates.
//!
//! `TtsPlatform::GetInstance()` is declared in the header and defined by each
//! platform implementation, which is not in this slice. It is not ported here.
//!
//! The trait takes two type parameters: `U`, the utterance type of
//! `TtsUtterance`, and `B`, the browser context type. Their associated types
//! must be named when a trait object is made, so they are parameters of the
//! trait and not of its methods.

use content_public_s2::browser_context::BrowserContext;
use content_public_s5::tts_controller::VoiceData;
use content_public_s5::tts_utterance::UtteranceContinuousParameters;

/// `content::TtsPlatform`.
pub trait TtsPlatform<U: ?Sized, B: BrowserContext + ?Sized> {
    /// `PlatformImplSupported()`: whether this platform implementation is
    /// supported. The value does not change over time.
    fn platform_impl_supported(&self) -> bool;

    /// `PlatformImplInitialized()`: whether this platform implementation is
    /// initialized. If the platform is supported, this eventually returns true,
    /// when the asynchronous initialisation is completed. Other methods may fail
    /// if called when not yet initialized.
    fn platform_impl_initialized(&self) -> bool;

    /// `LoadBuiltInTtsEngine(browser_context)`: loads a built-in TTS engine if
    /// the platform has one. Calls `TtsController::RetrySpeakingQueuedUtterances`
    /// when the engine finishes loading.
    fn load_built_in_tts_engine(&self, browser_context: &B);

    /// `Speak(...)`: speaks `utterance` with the native voice `voice` and the
    /// parameters `params`, if possible. The utterance is never empty. A rate,
    /// pitch or volume of -1.0 is ignored.
    ///
    /// `did_start_speaking_callback` is called, either synchronously or not,
    /// with `true` when speech started, or with `false` when speech is not
    /// possible at the moment.
    fn speak(
        &self,
        utterance_id: i32,
        utterance: &str,
        lang: &str,
        voice: &VoiceData,
        params: &UtteranceContinuousParameters,
        did_start_speaking_callback: Box<dyn FnOnce(bool)>,
    );

    /// `StopSpeaking()`: stops speaking immediately. Returns true on success.
    fn stop_speaking(&self) -> bool;

    /// `IsSpeaking()`: whether any speech is ongoing.
    fn is_speaking(&self) -> bool;

    /// `GetVoices(out_voices)`: appends the voices of this platform to
    /// `out_voices`.
    fn get_voices(&self, out_voices: &mut Vec<VoiceData>);

    /// `Pause()`: pauses the current utterance, until `resume`, `speak` or
    /// `stop_speaking` is called.
    fn pause(&self);

    /// `Resume()`: resumes speaking the current utterance, if it was paused.
    fn resume(&self);

    /// `WillSpeakUtteranceWithVoice(utterance, voice_data)`: lets the platform
    /// monitor speech commands and the voices used for each one.
    fn will_speak_utterance_with_voice(&self, utterance: &mut U, voice_data: &VoiceData);

    /// `GetError()`.
    fn get_error(&self) -> String;

    /// `ClearError()`.
    fn clear_error(&self);

    /// `SetError(error)`.
    fn set_error(&self, error: &str);

    /// `Shutdown()`: shuts down the internal state of the platform, if
    /// supported. Other methods may do nothing afterwards.
    fn shutdown(&self);

    /// `FinalizeVoiceOrdering(voices)`: orders `voices` as the controller
    /// exposes them to clients, given the engine delegate and platform voices.
    fn finalize_voice_ordering(&self, voices: &mut Vec<VoiceData>);

    /// `RefreshVoices()`: updates the list of voices, and relays the update
    /// through `VoicesChanged`.
    fn refresh_voices(&self);
}

/// `TtsPlatform::GetInstance()`. The C++ asks the content client for the
/// platform, and the caller passes that answer here: `None` when the client
/// has none.
///
/// The C++ calls `NOTREACHED()` in that case and then returns
/// `TtsPlatformImpl::GetInstance()`. `NOTREACHED()` ends the process here, so
/// this port has no fallback.
///
/// # Panics
///
/// When `embedder_platform` is `None`.
pub fn get_instance<P: ?Sized>(embedder_platform: Option<&P>) -> &P {
    match embedder_platform {
        Some(platform) => platform,
        None => unreachable!("NOTREACHED: the content client provides no TTS platform"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_instance_returns_the_embedder_platform() {
        let platform = 7u8;
        assert!(std::ptr::eq(get_instance(Some(&platform)), &platform));
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn get_instance_without_an_embedder_platform_is_not_reached() {
        let _ = get_instance::<u8>(None);
    }
}
