// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/tts_controller.h`.
//!
//! The text-to-speech controller manages the speech engines and the queue of
//! utterances for all of the browser. The implementation,
//! `TtsControllerImpl`, is in `content/browser/speech`, which is not in this
//! slice. `VoiceData()` and `VoiceData(const VoiceData&)` are the derived
//! `Default` and `Clone`, and the C++ constructor sets `remote` and `native` to
//! false, as this port does.
//!
//! Differences from the C++:
//!
//! - The observers are `Weak` pointers, which are not owned. The C++ raw
//!   pointers are the same.
//! - `GetInstance()` and `SkipAddNetworkChangeObserverForTests` are associated
//!   functions. The state of the singleton is kept by the implementation.
//! - `base::ScopedObservationTraits` is
//!   [`scoped_observation_add_observer`] and [`scoped_observation_remove_observer`].
//! - Strings are `&str` or `String`, and the callbacks are `Box<dyn FnOnce>`.

use crate::tts_utterance::{TtsEventType, TtsUtterance, UtteranceEventDelegate};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};
use url_s2::gurl::GURL;

/// `content::VoiceData`: information about one voice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VoiceData {
    /// The name of the voice.
    pub name: String,
    /// The language of the voice.
    pub lang: String,
    /// The engine that implements the voice.
    pub engine_id: String,
    /// The events that the voice reports.
    pub events: BTreeSet<TtsEventType>,
    /// Whether the synthesis is a remote network resource. A remote voice may
    /// have a higher latency, and may cost bandwidth.
    pub remote: bool,
    /// Whether the voice is implemented by the platform's subclass of
    /// `TtsPlatformImpl`. `false` for a voice of an embedder.
    pub native: bool,
    /// The identifier of the native voice.
    pub native_voice_identifier: String,
}

/// `content::LanguageInstallStatus`: the state of the voice of a language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LanguageInstallStatus {
    /// `NOT_INSTALLED`.
    NotInstalled,
    /// `INSTALLING`.
    Installing,
    /// `INSTALLED`.
    Installed,
    /// `FAILED`.
    Failed,
    /// `UNKNOWN`.
    Unknown,
}

/// `content::TtsEngineDelegate`: delegates the requests to the engines of the
/// embedder.
pub trait TtsEngineDelegate {
    /// `content::BrowserContext`.
    type BrowserContext: ?Sized;
    /// `content::TtsUtterance`.
    type Utterance: ?Sized;

    /// `GetVoices`: appends the voices that `source_url` may use to
    /// `out_voices`.
    fn get_voices(
        &self,
        browser_context: &Self::BrowserContext,
        source_url: &GURL,
        out_voices: &mut Vec<VoiceData>,
    );

    /// `Speak`: speaks `utterance` with `voice`.
    fn speak(&self, utterance: &Self::Utterance, voice: &VoiceData);

    /// `Stop`: stops speaking `utterance`.
    fn stop(&self, utterance: &Self::Utterance);

    /// `Pause`: pauses in the middle of `utterance`.
    fn pause(&self, utterance: &Self::Utterance);

    /// `Resume`: resumes `utterance`.
    fn resume(&self, utterance: &Self::Utterance);

    /// `UninstallLanguageRequest`: sends an `UninstallLanguageRequest` event to
    /// the extensions.
    fn uninstall_language_request(
        &self,
        browser_context: &Self::BrowserContext,
        lang: &str,
        client_id: &str,
        source: i32,
        uninstall_immediately: bool,
    );

    /// `InstallLanguageRequest`: sends an `InstallLanguageRequest` event to the
    /// extensions.
    fn install_language_request(
        &self,
        browser_context: &Self::BrowserContext,
        lang: &str,
        client_id: &str,
        source: i32,
    );

    /// `LanguageStatusRequest`: asks for the installation status of the voice
    /// of a language.
    fn language_status_request(
        &self,
        browser_context: &Self::BrowserContext,
        lang: &str,
        client_id: &str,
        source: i32,
    );

    /// `LoadBuiltInTtsEngine`.
    fn load_built_in_tts_engine(&self, browser_context: &Self::BrowserContext);

    /// `IsBuiltInTtsEngineInitialized`.
    fn is_built_in_tts_engine_initialized(&self, browser_context: &Self::BrowserContext) -> bool;
}

/// `content::VoicesChangedDelegate`: told when the set of voices changes.
pub trait VoicesChangedDelegate {
    /// `OnVoicesChanged`.
    fn on_voices_changed(&self);
}

/// `content::UpdateLanguageStatusDelegate`: told when the status of the voice
/// of a language changes.
pub trait UpdateLanguageStatusDelegate {
    /// `content::BrowserContext`.
    type BrowserContext: ?Sized;

    /// `OnUpdateLanguageStatus`.
    fn on_update_language_status(
        &self,
        browser_context: &Self::BrowserContext,
        lang: &str,
        install_status: LanguageInstallStatus,
        error: &str,
    );
}

/// `content::TtsController`: the single controller of the text-to-speech.
pub trait TtsController {
    /// `content::BrowserContext`.
    type BrowserContext: ?Sized;
    /// `content::TtsUtterance`.
    type Utterance: TtsUtterance + ?Sized;
    /// `content::TtsEngineDelegate`.
    type TtsEngineDelegate: TtsEngineDelegate<BrowserContext = Self::BrowserContext, Utterance = Self::Utterance>
        + ?Sized;
    /// `content::TtsPlatform`, the platform's speech implementation.
    type TtsPlatform: ?Sized;

    /// `GetInstance()`: the single instance.
    fn get_instance() -> &'static Self
    where
        Self: Sized;

    /// `SkipAddNetworkChangeObserverForTests`.
    fn skip_add_network_change_observer_for_tests(enabled: bool)
    where
        Self: Sized;

    /// `IsSpeaking`: whether an utterance is being spoken.
    fn is_speaking(&self) -> bool;

    /// `SpeakOrEnqueue`: speaks `utterance`. When its flag to flush the queue
    /// is set, the queue and the current utterance are cleared, and this one is
    /// spoken at once. Otherwise it is added to the queue.
    fn speak_or_enqueue(&self, utterance: Box<Self::Utterance>);

    /// `Stop()`: stops all utterances, and flushes the queue. Also leaves the
    /// pause mode.
    fn stop(&self);

    /// `Stop(source_url)`: stops the current utterance if it matches
    /// `source_url`.
    fn stop_for_source(&self, source_url: &GURL);

    /// `Pause()`: pauses the speech queue.
    fn pause(&self);

    /// `Resume()`: resumes speaking.
    fn resume(&self);

    /// `UpdateLanguageStatus`: called by the embedder when the status of the
    /// voice of a language changes.
    fn update_language_status(
        &self,
        browser_context: &Self::BrowserContext,
        lang: &str,
        install_status: LanguageInstallStatus,
        error: &str,
    );

    /// `AddUpdateLanguageStatusDelegate`.
    fn add_update_language_status_delegate(
        &self,
        delegate: Weak<dyn UpdateLanguageStatusDelegate<BrowserContext = Self::BrowserContext>>,
    );

    /// `RemoveUpdateLanguageStatusDelegate`.
    fn remove_update_language_status_delegate(
        &self,
        delegate: &Weak<dyn UpdateLanguageStatusDelegate<BrowserContext = Self::BrowserContext>>,
    );

    /// `UninstallLanguageRequest`: requests the removal of the installed voice
    /// of a language. `source` is defined by the delegates and embedders. When
    /// `uninstall_immediately` is false, the recent usage may decide when.
    fn uninstall_language_request(
        &self,
        browser_context: &Self::BrowserContext,
        lang: &str,
        client_id: &str,
        source: i32,
        uninstall_immediately: bool,
    );

    /// `InstallLanguageRequest`: requests the installation of a voice for a
    /// language. `source` is defined by the delegates and embedders.
    fn install_language_request(
        &self,
        browser_context: &Self::BrowserContext,
        lang: &str,
        client_id: &str,
        source: i32,
    );

    /// `LanguageStatusRequest`: requests the installation status of the voice of
    /// a language.
    fn language_status_request(
        &self,
        browser_context: &Self::BrowserContext,
        lang: &str,
        client_id: &str,
        source: i32,
    );

    /// `OnTtsEvent`: handles an event from the speech engine. The event goes to
    /// the callback of the utterance. A completion or error event finishes the
    /// utterance, and starts the next one. A missing `char_index` or `length` is
    /// -1.
    fn on_tts_event(
        &self,
        utterance_id: i32,
        event_type: TtsEventType,
        char_index: i32,
        length: i32,
        error_message: &str,
    );

    /// `OnTtsUtteranceBecameInvalid`: the utterance is no longer valid, for
    /// example because its `WebContents` was destroyed. It must not be spoken.
    fn on_tts_utterance_became_invalid(&self, utterance_id: i32);

    /// `GetVoices`: appends the native voice, if supported, and the voices of
    /// the engines, that `source_url` may use.
    fn get_voices(
        &self,
        browser_context: &Self::BrowserContext,
        source_url: &GURL,
        out_voices: &mut Vec<VoiceData>,
    );

    /// `VoicesChanged`: the set of voices may have changed, and must be queried
    /// again.
    fn voices_changed(&self);

    /// `AddVoicesChangedDelegate`.
    fn add_voices_changed_delegate(&self, delegate: Weak<dyn VoicesChangedDelegate>);

    /// `RemoveVoicesChangedDelegate`.
    fn remove_voices_changed_delegate(&self, delegate: &Weak<dyn VoicesChangedDelegate>);

    /// `RemoveUtteranceEventDelegate`: cancels the speech of every utterance
    /// with `delegate`, and removes those utterances from the queue. The
    /// delegate is identified by its address.
    fn remove_utterance_event_delegate(
        &self,
        delegate: &dyn UtteranceEventDelegate<Self::Utterance>,
    );

    /// `SetTtsEngineDelegate`. `None` removes the delegate.
    fn set_tts_engine_delegate(&self, delegate: Option<Weak<Self::TtsEngineDelegate>>);

    /// `GetTtsEngineDelegate`: `None` when there is no delegate.
    fn get_tts_engine_delegate(&self) -> Option<Rc<Self::TtsEngineDelegate>>;

    /// `RefreshVoices`: asks the platform to update its voices, which are then
    /// reported by `VoicesChanged`.
    fn refresh_voices(&self);

    /// `SetTtsPlatform`, for tests. The C++ stores the pointer as it is, so
    /// `None` is allowed.
    fn set_tts_platform(&self, tts_platform: Option<&Self::TtsPlatform>);

    /// `QueueSize`: the number of utterances in the queue.
    fn queue_size(&self) -> usize;

    /// `StripSSML`: gives the text of `utterance` without the SSML markup to
    /// `callback`.
    fn strip_ssml(&self, utterance: &str, callback: Box<dyn FnOnce(String)>);
}

/// `base::ScopedObservationTraits<TtsController, VoicesChangedDelegate>::AddObserver`.
pub fn scoped_observation_add_observer<C: TtsController + ?Sized>(
    source: &C,
    observer: Weak<dyn VoicesChangedDelegate>,
) {
    source.add_voices_changed_delegate(observer);
}

/// `base::ScopedObservationTraits<TtsController, VoicesChangedDelegate>::RemoveObserver`.
pub fn scoped_observation_remove_observer<C: TtsController + ?Sized>(
    source: &C,
    observer: &Weak<dyn VoicesChangedDelegate>,
) {
    source.remove_voices_changed_delegate(observer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_data_default_is_not_remote_or_native() {
        let voice = VoiceData::default();
        assert!(!voice.remote);
        assert!(!voice.native);
        assert!(voice.events.is_empty());
        assert!(voice.name.is_empty());
        assert!(voice.native_voice_identifier.is_empty());
    }
}
