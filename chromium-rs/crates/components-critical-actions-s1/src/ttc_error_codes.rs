// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ttc/app/public/error_codes.h` and `.cc`.

use std::fmt;

/// `ttc::ErrorCode`: errors that end a TTC session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ErrorCode {
    // The 0-1000 errors map to the ServerErrorNotification frame's ErrorCode in
    // the proto.
    #[default]
    Unknown = 0,
    RateLimited = 1,
    SafetyBlocked = 2,
    InternalBackendError = 3,
    SessionExpired = 4,
    // 1000+ are for client-side errors.
    /// The RemoteModelExecutor is not available.
    OptimizationGuideUnavailable = 1001,
    /// Encountered a failure when trying to create a RemoteModelExecutionSession.
    ExecutionSessionCreationFailed = 1002,
    /// No usable microphone was detected.
    AudioNoMicrophoneDetected = 1003,
    /// The microphone is already in use by another application.
    AudioMicrophoneInUse = 1004,
    /// Audio capture encountered an unknown error.
    AudioUnknownError = 1005,
    /// The backend didn't respond to the session setup request in time.
    SetupTimeout = 1006,
    /// The active session timed out due to user inactivity (no speech or audio).
    InactivityTimeout = 1007,
    /// The user's account does not have permission to access TTC.
    PermissionDenied = 1008,
}

impl ErrorCode {
    /// `ErrorCode::kMaxServerErrorCode`.
    pub const MAX_SERVER_ERROR_CODE: ErrorCode = ErrorCode::SessionExpired;
}

impl fmt::Display for ErrorCode {
    /// `operator<<(std::ostream&, ErrorCode)`: the name without the `k`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            ErrorCode::Unknown => "Unknown",
            ErrorCode::RateLimited => "RateLimited",
            ErrorCode::SafetyBlocked => "SafetyBlocked",
            ErrorCode::InternalBackendError => "InternalBackendError",
            ErrorCode::SessionExpired => "SessionExpired",
            ErrorCode::OptimizationGuideUnavailable => "OptimizationGuideUnavailable",
            ErrorCode::ExecutionSessionCreationFailed => "ExecutionSessionCreationFailed",
            ErrorCode::AudioNoMicrophoneDetected => "AudioNoMicrophoneDetected",
            ErrorCode::AudioMicrophoneInUse => "AudioMicrophoneInUse",
            ErrorCode::AudioUnknownError => "AudioUnknownError",
            ErrorCode::SetupTimeout => "SetupTimeout",
            ErrorCode::InactivityTimeout => "InactivityTimeout",
            ErrorCode::PermissionDenied => "PermissionDenied",
        };
        f.write_str(name)
    }
}
