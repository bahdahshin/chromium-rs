// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ttc/app/public/debug_sink.h`.
//!
//! The nested types of the C++ `DebugSink` are top-level types here, because a
//! Rust trait cannot contain types.

use chromium_base::time::TimeDelta;

use crate::ttc_server_journal_event::ServerJournalEvent;

/// `DebugSink::SetupRequest`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetupRequest;

/// `DebugSink::AudioInput`. `pcm` is exactly what was put into the frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioInput {
    pub pcm: Vec<i16>,
}

/// `DebugSink::TextInput`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextInput {
    pub text: String,
}

/// `DebugSink::ContextUpdate`: the URL of the active tab and the size of its
/// content.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContextUpdate {
    pub url: String,
    pub content_bytes: usize,
}

/// `DebugSink::ToolsetUpdate`: the tools offered to the server.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolsetUpdate {
    pub tool_names: Vec<String>,
}

/// `DebugSink::ToolCallResponse`: the response to the server's ToolCall with the
/// same `call_id`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolCallResponse {
    pub call_id: String,
    pub response_json: String,
    /// The MIME type and size of the response's image, if it has one.
    pub image_mime_type: String,
    pub image_bytes: usize,
}

/// `DebugSink::PlaybackStatus`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaybackStatus {
    pub playback_progress: TimeDelta,
    pub playback_complete: bool,
    pub generation_id: i64,
}

/// `DebugSink::CloseRequest`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CloseRequest {
    pub reason: String,
}

/// `DebugSink::AudioStreamEnd`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioStreamEnd;

/// `DebugSink::ClientFrame`: the frames the client sends.
#[derive(Clone, Debug, PartialEq)]
pub enum ClientFrame {
    SetupRequest(SetupRequest),
    AudioInput(AudioInput),
    TextInput(TextInput),
    ContextUpdate(ContextUpdate),
    ToolsetUpdate(ToolsetUpdate),
    ToolCallResponse(ToolCallResponse),
    PlaybackStatus(PlaybackStatus),
    CloseRequest(CloseRequest),
    AudioStreamEnd(AudioStreamEnd),
}

/// `DebugSink::SessionStatus`: the server's SessionStatusResponse.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionStatus {
    pub server_session_id: String,
    pub state: String,
    /// Explains a rejection.
    pub diagnostic: String,
}

/// `DebugSink::AudioOutput`: audio exactly as the server sent it, before
/// playback.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioOutput {
    pub sequence_number: i64,
    pub pcm: Vec<i16>,
}

/// `DebugSink::Transcript`: a transcript of the user's speech (`is_input`) or of
/// the reply.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Transcript {
    pub is_input: bool,
    pub text: String,
}

/// `DebugSink::TurnComplete`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TurnComplete;

/// `DebugSink::Interrupted`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Interrupted;

/// `DebugSink::ToolCall`. `call_id` is the server's identifier for the call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolCall {
    pub call_id: String,
    pub name: String,
    pub arguments_json: String,
}

/// `DebugSink::ServerError`: either a ServerErrorNotification, or a server
/// response that could not be used. `code` is then the name of the problem,
/// e.g. "UnparsableServerFrame".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerError {
    pub code: String,
    pub message: String,
}

/// `DebugSink::GoAway`: the server asked the client to disconnect within
/// `time_left_ms`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GoAway {
    pub time_left_ms: i64,
}

/// `DebugSink::ModelTurnState`: the server's `ModelTurnStateUpdate`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelTurnState {
    pub state: String,
    pub generation_id: i64,
}

/// `DebugSink::UserTurnState`: the server's `UserTurnStateUpdate`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserTurnState {
    pub state: String,
}

/// `DebugSink::UnknownFrame`: a frame of a type this client does not know.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnknownFrame;

/// `DebugSink::ServerFrame`: the frames the server sends.
#[derive(Clone, Debug, PartialEq)]
pub enum ServerFrame {
    SessionStatus(SessionStatus),
    AudioOutput(AudioOutput),
    Transcript(Transcript),
    TurnComplete(TurnComplete),
    Interrupted(Interrupted),
    ToolCall(ToolCall),
    ServerError(ServerError),
    GoAway(GoAway),
    ServerJournalEvent(ServerJournalEvent),
    ModelTurnState(ModelTurnState),
    UserTurnState(UserTurnState),
    UnknownFrame(UnknownFrame),
}

/// `DebugSink::CaptureFormat`: the format of the microphone capture, before
/// conversion to what the server takes (16 kHz mono PCM16).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaptureFormat {
    pub sample_rate: i32,
    pub channels: i32,
    /// Set if the audio service processes the audio. Otherwise the browser
    /// converts the device format itself.
    pub processing: Option<CaptureProcessing>,
}

/// `DebugSink::CaptureFormat::Processing`: the audio service's processing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CaptureProcessing {
    pub echo_cancellation: bool,
    pub noise_suppression: bool,
    pub automatic_gain_control: bool,
}

/// `ttc::DebugSink`: typed instrumentation of a TTC session, from audio capture
/// to playback. All methods do nothing by default.
pub trait DebugSink {
    /// Capture has started, with the format of the device.
    fn on_capture_format(&mut self, _format: &CaptureFormat) {}

    /// The capture device reported being muted or unmuted.
    fn on_capture_muted(&mut self, _muted: bool) {}

    /// The level (RMS, from 0 to 1) of a chunk of captured audio.
    fn on_mic_level(&mut self, _rms: f32) {}

    /// The system's default audio output was muted or changed volume. `level` is
    /// from 0 to 1, or `None` if the device has no volume control.
    fn on_output_volume(&mut self, _muted: bool, _level: Option<f32>) {}

    /// A frame from the client to the server.
    fn on_client_frame(&mut self, _frame: &ClientFrame) {}

    /// A frame could not be sent because there is no session.
    fn on_frame_dropped(&mut self) {}

    fn on_transport_state_changed(&mut self, _connected: bool) {}

    /// A frame from the server to the client.
    fn on_server_frame(&mut self, _frame: &ServerFrame) {}

    /// The playback device reported an error.
    fn on_render_error(&mut self) {}
}
