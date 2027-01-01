// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/policy/remote_commands/crd/public/shared_crd_session.h`:
//! the interface of a Chrome Remote Desktop session that policy remote
//! commands start. The `.cc` only defines the special members of
//! `SessionParameters`, which are written out in [`SessionParameters`].
//!
//! ## Differences from the C++
//! - The two enum members of `SessionParameters` have no initializer in the
//!   C++ declaration, so the C++ leaves them unset. Here they take the first
//!   value of each enum. The `bool`s take the values in the declaration.

use chrome_browser_s4::crd_session_result_codes::ExtendedStartCrdSessionResultCode;

/// `SharedCrdSession::AccessCodeCallback`.
pub type AccessCodeCallback = Box<dyn FnOnce(&str)>;

/// `SharedCrdSession::ErrorCallback`.
pub type ErrorCallback = Box<dyn FnOnce(ExtendedStartCrdSessionResultCode, &str)>;

/// `SharedCrdSession::SessionFinishedCallback`.
pub type SessionFinishedCallback = Box<dyn FnOnce()>;

/// `SharedCrdSession::RequestOrigin`: the caller who initiated the request.
/// This should match `StartCrdSessionJobDelegate::RequestOrigin`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RequestOrigin {
    #[default]
    EnterpriseAdmin,
    ClassManagement,
}

/// `SharedCrdSession::AudioPlayback`: the audio playback mode for the CRD
/// session. This should match `StartCrdSessionJobDelegate::AudioPlayback`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AudioPlayback {
    #[default]
    LocalOnly,
    RemoteAndLocal,
    RemoteOnly,
}

/// `SharedCrdSession::SessionParameters`: a subset of the parameters of
/// `StartCrdSessionJobDelegate::SessionParameters`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionParameters {
    pub request_origin: RequestOrigin,
    pub audio_playback: AudioPlayback,
    pub viewer_email: Option<String>,
    pub terminate_upon_input: bool,
    pub show_confirmation_dialog: bool,
    pub allow_file_transfer: bool,
    pub allow_remote_input: bool,
    pub allow_clipboard_sync: bool,
}

impl Default for SessionParameters {
    fn default() -> Self {
        Self {
            request_origin: RequestOrigin::default(),
            audio_playback: AudioPlayback::default(),
            viewer_email: None,
            terminate_upon_input: false,
            show_confirmation_dialog: false,
            allow_file_transfer: false,
            allow_remote_input: true,
            allow_clipboard_sync: true,
        }
    }
}

/// `policy::SharedCrdSession`: the virtual methods are trait methods.
pub trait SharedCrdSession {
    /// `StartCrdHost`: starts the CRD host. `success_callback` receives the
    /// access code, `error_callback` the error, and
    /// `session_finished_callback` runs when the session ends.
    fn start_crd_host(
        &mut self,
        parameters: &SessionParameters,
        success_callback: AccessCodeCallback,
        error_callback: ErrorCallback,
        session_finished_callback: SessionFinishedCallback,
    );

    /// `TerminateSession`.
    fn terminate_session(&mut self);
}
