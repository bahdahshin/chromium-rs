// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/projector/projector_controller.h` and `.cc`.

use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_mojom::media::mojo::mojom::speech_recognition::SpeechRecognitionResult;

use crate::stand_ins::ProjectorClient;

/// The state of a new screencast, as the WebUI gets it. This is copied from
/// `NewScreencastPreconditionState` in
/// `ash/webui/projector_app/public/mojom/projector_types.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewScreencastPreconditionState {
    Disabled = 1,
    Enabled = 2,
    Hidden = 3,
}

/// The reason for the state of a new screencast. This is copied from
/// `NewScreencastPreconditionReason` in
/// `ash/webui/projector_app/public/mojom/projector_types.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewScreencastPreconditionReason {
    SodaInstallationErrorUnspecifiedError = 0,
    OnDeviceRecognitionNotSupported = 1,
    UserLocaleNotSupported = 2,
    InProjectorSession = 3,
    ScreenRecordingInProgress = 4,
    SodaDownloadInProgress = 5,
    OutOfDiskSpace = 6,
    NoMic = 7,
    DriveFsUnMounted = 8,
    DriveFsMountFailed = 9,
    Others = 10,
    SodaInstallationErrorNeedsReboot = 11,
    AudioCaptureDisabledByPolicy = 12,
    EnabledBySoda = 13,
    EnabledByServerSideSpeechRecognition = 14,
}

/// `ash::NewScreencastPrecondition`: whether a new screencast can start, and
/// why. Copied from `NewScreencastPrecondition` in the same mojom file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewScreencastPrecondition {
    pub state: NewScreencastPreconditionState,
    pub reasons: Vec<NewScreencastPreconditionReason>,
}

/// The switch that turns off the extended projector features, such as speech
/// recognition and DriveFS integration. It is used only in development.
const EXTENDED_PROJECTOR_FEATURES_DISABLED: &str = "projector-extended-features-disabled";

/// Interface to control projector in ash.
pub trait ProjectorController {
    /// Starts a capture mode session for the projector workflow, if no video
    /// recording is in progress. `storage_dir` is the name of the container
    /// directory of the screencasts. It is used to make the storage path.
    fn start_projector_session(&self, storage_dir: &str);

    /// Sets the client. It must be set before the controller is used.
    fn set_client(&self, client: Rc<dyn ProjectorClient>);

    /// Called when the speech recognition availability changes.
    fn on_speech_recognition_availability_changed(&self);

    /// Called when a transcription result from the microphone is ready.
    fn on_transcription(&self, result: &SpeechRecognitionResult);

    /// Called when the transcription fails.
    fn on_transcription_error(&self);

    /// Called when speech recognition stops. `forced` is true when the
    /// session was stopped before it finished processing.
    fn on_speech_recognition_stopped(&self, forced: bool);

    /// Whether a new projector session can start, and why not when it cannot.
    fn get_new_screencast_precondition(&self) -> NewScreencastPrecondition;
}

/// `ProjectorController::AreExtendedProjectorFeaturesDisabled()`: whether
/// `command_line` turns the extended features off. The C++ reads the command
/// line of the process, which has no counterpart here, so it is a parameter.
pub fn are_extended_projector_features_disabled(command_line: &CommandLine) -> bool {
    command_line.has_switch(EXTENDED_PROJECTOR_FEATURES_DISABLED)
}

interface_singleton!(ProjectorController, INSTANCE, debug_assert);
