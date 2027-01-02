// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/session_controller.h`. The header holds only
//! interfaces, so the C++ classes are the traits [`SessionController`] and
//! [`SessionControllerObserver`].
//!
//! The types that the C++ takes from other headers are:
//! - `SessionLifecycle`, `Speaker`, `AudioEnvelope`, `ErrorCode`, `DebugSink`:
//!   ported by other crates, and used as they are.
//! - `WarningCode`: ported in this crate.
//! - `ToolResponse`, `PendingToolCall`, `ToolDefinition`, `SessionJournal`,
//!   `Profile`: defined in headers that no crate has. They are associated types,
//!   so that the implementation chooses them.
//!
//! All methods take `&self`. An implementation keeps its state in cells, because
//! observers may call back into the controller while they are notified.

use std::rc::Rc;

use chrome_browser_s18::ttc_core_states::{SessionLifecycle, Speaker};
use chrome_browser_s8::ttc::app::public::audio_envelope::AudioEnvelope;
use chromium_base::value::Dict;
use components_critical_actions_s1::ttc_debug_sink::DebugSink;
use components_critical_actions_s1::ttc_error_codes::ErrorCode;
use ui_gfx_s1::geometry::Point;

use crate::warning_codes::WarningCode;

/// `SessionController::Observer`. Every method does nothing unless it is
/// overridden, as in C++.
pub trait SessionControllerObserver {
    /// The `ToolResponse` of the tool execution that is reported.
    type ToolResponse;

    fn on_session_lifecycle_changed(&self, _lifecycle: SessionLifecycle) {}
    fn on_model_turn_started(&self) {}
    fn on_model_turn_complete(&self) {}
    fn on_model_interrupted(&self) {}
    fn on_error(&self, _error: ErrorCode) {}
    fn on_warning(&self, _warning: WarningCode) {}
    fn on_tool_execution_completed(
        &self,
        _tool_name: &str,
        _arguments: &Dict,
        _response: &Self::ToolResponse,
    ) {
    }
    fn on_input_transcription(&self, _text: &str) {}
    fn on_output_transcription(&self, _text: &str) {}
    fn on_transcriptions_updated(&self, _user_transcript: &str, _model_transcript: &str) {}
    fn on_model_audio_envelope_ready(&self, _envelope: &AudioEnvelope) {}
    fn on_user_audio_level_update(&self, _audio_level: f32) {}
    /// TTC's own microphone control (`SetMicMuted()`) muted or unmuted the session.
    /// TTC stops or resumes capturing audio.
    fn on_mic_muted_changed(&self, _muted: bool) {}
    /// The party currently speaking changed.
    fn on_speaker_changed(&self, _speaker: Speaker) {}
    /// The voice-focused tab changed, possibly to one in another window. The
    /// session follows the window that the user is in. It is first sent
    /// asynchronously after the session starts, and not once it has finished.
    fn on_voice_focus_changed(&self) {}
    /// Microphone capture started or stopped.
    fn on_mic_capture_changed(&self, _capturing: bool) {}
    /// The user is taken to be pointing at `points`, in DIPs relative to the top
    /// left of the voice-focused contents. A report adds to those before it.
    fn on_pointer_locations_reported(&self, _points: &[Point]) {}
    /// Fresh page context (or a restriction or fetch failure update) was sent to
    /// the conversation.
    fn on_page_context_sent(&self) {}
}

/// High-level lifecycle coordinator for a TTC session. It manages the lifetime of
/// the session UI and the model interaction. It is agnostic of the transport
/// protocol of the backend.
pub trait SessionController {
    /// The profile that the session belongs to.
    type Profile: ?Sized;
    /// The journal where the session events are recorded.
    type Journal: ?Sized;
    /// A tool call that waits to run.
    type PendingToolCall;
    /// A tool that the session can use.
    type ToolDefinition;
    /// The result of a tool execution.
    type ToolResponse;

    /// Registers `observer`, and immediately calls its `on_session_lifecycle_changed`
    /// with the current lifecycle state of the session.
    fn add_observer(
        &self,
        observer: &Rc<dyn SessionControllerObserver<ToolResponse = Self::ToolResponse>>,
    );

    /// Removes `observer`, if it was added.
    fn remove_observer(
        &self,
        observer: &Rc<dyn SessionControllerObserver<ToolResponse = Self::ToolResponse>>,
    );

    /// Submits a user text query into the active session conversation.
    fn send_text_input(&self, text: &str);

    /// Called when the session encounters an error.
    fn on_error(&self, error: ErrorCode);

    /// Ends the session asynchronously.
    fn end_session_async(&self);

    /// The profile that the session belongs to.
    fn get_profile(&self) -> Option<&Self::Profile>;

    /// Instrumentation for `chrome://ttc-internals`. `None` unless the TTC debug
    /// tools are enabled. Valid for the lifetime of the controller.
    fn get_debug_sink(&self) -> Option<&dyn DebugSink>;

    /// The journal that the events of this session are recorded in.
    fn get_journal(&self) -> &Self::Journal;

    /// The current lifecycle state of this session.
    fn get_session_lifecycle(&self) -> SessionLifecycle;

    /// Sets the current lifecycle state of this session.
    fn set_session_lifecycle(&self, lifecycle: SessionLifecycle);

    /// Sets the server-assigned session ID for this session.
    fn set_session_id(&self, session_id: &str);

    /// Queues the tools in `tool_calls` to run one at a time, in order, calling
    /// each call's callback with its result or an error. Once a call fails, the
    /// remaining queued calls and the later calls of the same model turn are
    /// cancelled with `kActionsCancelled`, without being run. `tool_calls` must
    /// not be empty.
    fn process_tool_call_batch(&self, tool_calls: Vec<Self::PendingToolCall>);

    /// Returns the tools that the session can use.
    fn get_tool_definitions(&self) -> Vec<Self::ToolDefinition>;

    /// Called when the loudness of the captured microphone audio changes.
    /// `audio_level` is normalized to the range `[0, 1]`.
    fn user_audio_level_update(&self, audio_level: f32);

    /// Called by the conversation when microphone capture starts or stops.
    fn on_mic_capture_changed(&self, capturing: bool);

    /// Called by the conversation when the system mutes or unmutes the microphone.
    /// Capture keeps running while muted, so audio capture callbacks and audio
    /// level updates continue, at zero. TTC's own mute (`SetMicMuted()`) stops
    /// capture instead, and does not call this. `at_stream_start` is true when the
    /// microphone was already muted as the capture started.
    fn on_system_mic_mute_changed(&self, muted: bool, at_stream_start: bool);

    /// Called by the conversation for the model turn lifecycle and transcripts.
    /// `on_model_turn_started` also starts a new model turn for the queued tool
    /// execution.
    fn on_model_turn_started(&self);
    fn on_model_turn_complete(&self);
    fn on_model_interrupted(&self);

    /// The backend streams the transcription of each turn in increments: `text` is
    /// the next piece of the user's (input) or the model's (output) transcription,
    /// not the whole transcription so far.
    fn on_input_transcription(&self, text: &str);
    fn on_output_transcription(&self, text: &str);

    fn on_model_audio_envelope_ready(&self, envelope: &AudioEnvelope);

    /// Called by the conversation when the party currently speaking changes.
    fn on_speaker_changed(&self, speaker: Speaker);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// An observer that only counts the lifecycle changes it is told about.
    #[derive(Default)]
    struct Counting {
        lifecycle_changes: Cell<u32>,
    }

    impl SessionControllerObserver for Counting {
        type ToolResponse = ();
        fn on_session_lifecycle_changed(&self, _lifecycle: SessionLifecycle) {
            self.lifecycle_changes.set(self.lifecycle_changes.get() + 1);
        }
    }

    /// An observer that overrides nothing.
    struct Silent;
    impl SessionControllerObserver for Silent {
        type ToolResponse = ();
    }

    #[test]
    fn default_observer_methods_do_nothing() {
        let silent = Silent;
        silent.on_model_turn_started();
        silent.on_error(ErrorCode::default());
        silent.on_warning(WarningCode::SpeakerMuted);
        silent.on_voice_focus_changed();
        silent.on_pointer_locations_reported(&[]);
        silent.on_tool_execution_completed("tool", &Dict::new(), &());
    }

    #[test]
    fn overridden_observer_method_is_called() {
        let counting = Counting::default();
        counting.on_session_lifecycle_changed(SessionLifecycle::Live);
        counting.on_session_lifecycle_changed(SessionLifecycle::Finished);
        assert_eq!(2, counting.lifecycle_changes.get());
    }
}
