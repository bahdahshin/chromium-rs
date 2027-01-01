// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/dictation/stream_provider.h`.

/// `DictationStreamEndTrigger`: what requests or causes a stream to end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DictationStreamEndTrigger {
    /// The user clicked 'Done' in the bubble UI.
    DoneButton,
    /// The user clicked 'Cancel' or 'X' in the bubble UI.
    CancelButton,
    /// The user pressed the dictation toggle hotkey.
    HotkeyToggle,
    /// The user released the held dictation hotkey.
    HotkeyHoldReleased,
    /// The hold ended due to blur, tab switch, or a secondary key.
    HotkeyHoldAbort,
    /// The user pressed Esc.
    EscapeKey,
    /// The user pressed Enter.
    EnterKey,
    /// The user typed text into an editable element.
    UserTyping,
    /// Focus changed away or to a non-editable element.
    FocusChange,
    /// A new session or stream was started elsewhere.
    NewSessionTriggered,
    /// Speech recognition completed by the server. Kept for server-side
    /// endpointing.
    SpeechComplete,
    /// Speech recognition service error.
    SpeechError,
    /// Session or controller shutdown.
    Shutdown,
    /// The stream object was destroyed before an explicit stop.
    Destructor,
    /// Test-only trigger where the specific trigger is irrelevant.
    Test,
}

/// `StreamErrorReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamErrorReason {
    /// No error code was provided, or the stream is not failed.
    None = 0,
    /// An unrecognized or generic error code was provided.
    Unknown = 1,
    /// No microphone is available or accessible.
    NoMicrophone = 2,
}

impl StreamErrorReason {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: Self = Self::NoMicrophone;
}

/// `StreamProvider::StreamState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamState {
    Initializing,
    Failed,
    Transcribing,
    Complete,
}

/// `StreamProvider`: an interface to a Dictation stream that provides the
/// dictated text.
pub trait StreamProvider {
    /// The target that the output is committed to.
    type Target: ?Sized;

    /// `BindToTargetAndConnect(target)`: sets the target for the output, and
    /// starts listening and transcribing. The target must outlive the provider
    /// until `detach_target` is called.
    fn bind_to_target_and_connect(&mut self, target: &mut Self::Target);

    /// `DetachTarget()`: releases the non-owning reference to the target.
    fn detach_target(&mut self) {}

    /// `Stop(trigger)`: stops listening and transcribing.
    fn stop(&mut self, trigger: DictationStreamEndTrigger);

    /// `OnTranscriptionUpdated(data, is_final)`. The text is bytes, as in
    /// the C++ `std::string`.
    fn on_transcription_updated(&mut self, data: &[u8], is_final: bool);

    /// `OnStreamStateChanged(state, reason)`.
    fn on_stream_state_changed(&mut self, state: StreamState, reason: StreamErrorReason);

    /// `GetState()`.
    fn get_state(&self) -> StreamState;

    /// `GetTarget()`: the bound target, if any.
    fn get_target(&mut self) -> Option<&mut Self::Target>;

    /// `GetTarget() const`: the bound target, if any.
    fn get_target_ref(&self) -> Option<&Self::Target>;
}
