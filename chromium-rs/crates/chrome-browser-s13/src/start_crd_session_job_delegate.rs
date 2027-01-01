// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/policy/remote_commands/crd/start_crd_session_job_delegate.{h,cc}`.

use chrome_browser_s4::crd_session_result_codes::ExtendedStartCrdSessionResultCode;
use chromium_base::time::TimeDelta;

/// `StartCrdSessionJobDelegate::AccessCodeCallback`.
pub type AccessCodeCallback = Box<dyn FnOnce(&str)>;

/// `StartCrdSessionJobDelegate::ErrorCallback`.
pub type ErrorCallback = Box<dyn FnOnce(ExtendedStartCrdSessionResultCode, &str)>;

/// `StartCrdSessionJobDelegate::SessionEndCallback`.
pub type SessionEndCallback = Box<dyn FnOnce()>;

/// `StartCrdSessionJobDelegate::RequestOrigin`: who started the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestOrigin {
    EnterpriseAdmin,
    ClassManagement,
}

/// `StartCrdSessionJobDelegate::AudioPlayback`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioPlayback {
    LocalOnly,
    RemoteAndLocal,
    RemoteOnly,
}

/// `StartCrdSessionJobDelegate::SessionParameters`: the parameters that start
/// the CRD host.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionParameters {
    pub user_name: String,
    pub admin_email: Option<String>,
    pub request_origin: RequestOrigin,
    /// Audio is not streamed to the client by default for enterprise sessions.
    pub audio_playback: AudioPlayback,
    pub terminate_upon_input: bool,
    pub show_confirmation_dialog: bool,
    pub curtain_local_user_session: bool,
    pub allow_troubleshooting_tools: bool,
    pub show_troubleshooting_tools: bool,
    pub allow_reconnections: bool,
    pub allow_file_transfer: bool,
    pub allow_remote_input: bool,
    /// When disabled, clipboard synchronization is not allowed, whatever the
    /// RemoteAccessHostClipboardSizeBytes policy says.
    pub allow_clipboard_sync: bool,
    pub connection_auto_accept_timeout: Option<TimeDelta>,
    pub maximum_session_duration: Option<TimeDelta>,
}

impl Default for SessionParameters {
    fn default() -> Self {
        Self {
            user_name: String::new(),
            admin_email: None,
            request_origin: RequestOrigin::EnterpriseAdmin,
            audio_playback: AudioPlayback::LocalOnly,
            terminate_upon_input: false,
            show_confirmation_dialog: false,
            curtain_local_user_session: false,
            allow_troubleshooting_tools: false,
            show_troubleshooting_tools: false,
            allow_reconnections: false,
            allow_file_transfer: false,
            allow_remote_input: true,
            allow_clipboard_sync: true,
            connection_auto_accept_timeout: None,
            maximum_session_duration: None,
        }
    }
}

/// `StartCrdSessionJobDelegate`: the methods that a remote command uses to
/// start and stop a CRD session.
pub trait StartCrdSessionJobDelegate {
    /// Checks if an active CRD session exists.
    fn has_active_session(&self) -> bool;

    /// Terminates the currently active CRD session.
    fn terminate_session(&mut self);

    /// Starts the CRD host and gets the access code. `session_finished_callback`
    /// runs when the active session ends.
    fn start_crd_host_and_get_code(
        &mut self,
        parameters: &SessionParameters,
        success_callback: AccessCodeCallback,
        error_callback: ErrorCallback,
        session_finished_callback: SessionEndCallback,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_session_parameters() {
        let parameters = SessionParameters::default();
        assert_eq!(parameters.user_name, "");
        assert_eq!(parameters.admin_email, None);
        assert_eq!(parameters.request_origin, RequestOrigin::EnterpriseAdmin);
        assert_eq!(parameters.audio_playback, AudioPlayback::LocalOnly);
        assert!(!parameters.terminate_upon_input);
        assert!(!parameters.show_confirmation_dialog);
        assert!(!parameters.curtain_local_user_session);
        assert!(!parameters.allow_troubleshooting_tools);
        assert!(!parameters.show_troubleshooting_tools);
        assert!(!parameters.allow_reconnections);
        assert!(!parameters.allow_file_transfer);
        assert!(parameters.allow_remote_input);
        assert!(parameters.allow_clipboard_sync);
        assert_eq!(parameters.connection_auto_accept_timeout, None);
        assert_eq!(parameters.maximum_session_duration, None);
    }

    #[test]
    fn copies_are_equal() {
        let parameters = SessionParameters {
            admin_email: Some("admin@example.com".to_owned()),
            audio_playback: AudioPlayback::RemoteOnly,
            ..SessionParameters::default()
        };
        assert_eq!(parameters.clone(), parameters);
        assert_ne!(SessionParameters::default(), parameters);
    }
}
