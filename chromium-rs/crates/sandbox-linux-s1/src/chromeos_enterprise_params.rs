// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/chromeos/chromeos_enterprise_params.h` and `.cc`.
//!
//! The parameters are stored as a [`Dict`], as the C++ code stores them as a
//! `base::DictValue`. Each key is read with its default when it is missing or
//! has the wrong type.

use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, Value};
use device_bluetooth_s10::values_util::{time_delta_to_value, value_ptr_to_time_delta};

const SUPPRESS_USER_DIALOGS: &str = "suppressUserDialogs";
const SUPPRESS_NOTIFICATIONS: &str = "suppressNotifications";
const CURTAIN_LOCAL_USER_SESSION: &str = "curtainLocalUserSession";
const TERMINATE_UPON_INPUT: &str = "terminateUponInput";
const ALLOW_TROUBLESHOOTING_TOOLS: &str = "allowTroubleshootingTools";
const SHOW_TROUBLESHOOTING_TOOLS: &str = "showTroubleshootingTools";
const ALLOW_RECONNECTIONS: &str = "allowReconnections";
const ALLOW_FILE_TRANSFER: &str = "allowFileTransfer";
const CONNECTION_DIALOG_REQUIRED: &str = "connectionDialogRequired";
const CONNECTION_AUTO_ACCEPT_TIMEOUT: &str = "connectionAutoAcceptTimeout";
const MAXIMUM_SESSION_DURATION: &str = "maximumSessionDuration";
const ALLOW_REMOTE_INPUT: &str = "allowRemoteInput";
const ALLOW_CLIPBOARD_SYNC: &str = "allowClipboardSync";
const CHROME_OS_ENTERPRISE_REQUEST_ORIGIN: &str = "chromeOsEnterpriseRequestOrigin";
const REQUEST_ORIGIN_CLASS_MANAGEMENT: &str = "classManagement";
const REQUEST_ORIGIN_ENTERPRISE_ADMIN: &str = "enterpriseAdmin";
// The C++ constant is spelled `kRequestOriginUknown`. The stored text is kept.
const REQUEST_ORIGIN_UKNOWN: &str = "requestOriginUnknown";
const CHROME_OS_ENTERPRISE_AUDIO_PLAYBACK: &str = "chromeOsEnterpriseAudioPlayback";
const AUDIO_PLAYBACK_LOCAL_ONLY: &str = "localOnly";
const AUDIO_PLAYBACK_REMOTE_AND_LOCAL: &str = "remoteAndLocal";
const AUDIO_PLAYBACK_REMOTE_ONLY: &str = "remoteOnly";
const AUDIO_PLAYBACK_UNKNOWN: &str = "audioPlaybackUnknown";

/// `ChromeOsEnterpriseRequestOrigin`: the caller who initiated the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeOsEnterpriseRequestOrigin {
    Unknown,
    EnterpriseAdmin,
    ClassManagement,
}

/// `ChromeOsEnterpriseAudioPlayback`: where to route audio from the local host
/// during the CRD session, where a remote client is viewing the local host's
/// screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeOsEnterpriseAudioPlayback {
    Unknown,
    LocalOnly,
    RemoteAndLocal,
    RemoteOnly,
}

/// `ChromeOsEnterpriseParams`: ChromeOS enterprise specific parameters. These
/// parameters are not exposed through the public Mojom APIs, for security
/// reasons.
#[derive(Clone, Debug, PartialEq)]
pub struct ChromeOsEnterpriseParams {
    // Local machine configuration.
    pub suppress_user_dialogs: bool,
    pub suppress_notifications: bool,
    pub terminate_upon_input: bool,
    pub curtain_local_user_session: bool,
    pub maximum_session_duration: TimeDelta,
    pub allow_remote_input: bool,
    pub allow_clipboard_sync: bool,

    // Remote machine configuration.
    pub show_troubleshooting_tools: bool,
    pub allow_troubleshooting_tools: bool,
    pub allow_reconnections: bool,
    pub allow_file_transfer: bool,
    pub connection_dialog_required: bool,
    pub request_origin: ChromeOsEnterpriseRequestOrigin,
    pub audio_playback: ChromeOsEnterpriseAudioPlayback,

    // Both local and remote machine configuration.
    pub connection_auto_accept_timeout: TimeDelta,
}

impl Default for ChromeOsEnterpriseParams {
    /// The C++ member initializers: `false`, `true` for the two `allow_`
    /// input and clipboard settings, `kUnknown` for both enums, and zero for
    /// the durations.
    fn default() -> Self {
        Self {
            suppress_user_dialogs: false,
            suppress_notifications: false,
            terminate_upon_input: false,
            curtain_local_user_session: false,
            maximum_session_duration: TimeDelta::ZERO,
            allow_remote_input: true,
            allow_clipboard_sync: true,
            show_troubleshooting_tools: false,
            allow_troubleshooting_tools: false,
            allow_reconnections: false,
            allow_file_transfer: false,
            connection_dialog_required: false,
            request_origin: ChromeOsEnterpriseRequestOrigin::Unknown,
            audio_playback: ChromeOsEnterpriseAudioPlayback::Unknown,
            connection_auto_accept_timeout: TimeDelta::ZERO,
        }
    }
}

/// `ConvertChromeOsEnterpriseAudioPlaybackToString`: the text that is stored
/// for a playback setting.
pub fn convert_chrome_os_enterprise_audio_playback_to_string(
    audio_playback: ChromeOsEnterpriseAudioPlayback,
) -> &'static str {
    match audio_playback {
        ChromeOsEnterpriseAudioPlayback::LocalOnly => AUDIO_PLAYBACK_LOCAL_ONLY,
        ChromeOsEnterpriseAudioPlayback::RemoteAndLocal => AUDIO_PLAYBACK_REMOTE_AND_LOCAL,
        ChromeOsEnterpriseAudioPlayback::RemoteOnly => AUDIO_PLAYBACK_REMOTE_ONLY,
        ChromeOsEnterpriseAudioPlayback::Unknown => AUDIO_PLAYBACK_UNKNOWN,
    }
}

/// `ConvertStringToChromeOsEnterpriseRequestOrigin`. Gives `None` for text that
/// is not a known origin. The C++ code reaches `NOTREACHED()` there, which ends
/// the process. Here the caller gets the default instead (see the crate
/// documentation).
fn convert_string_to_chrome_os_enterprise_request_origin(
    request_origin: &str,
) -> Option<ChromeOsEnterpriseRequestOrigin> {
    match request_origin {
        REQUEST_ORIGIN_CLASS_MANAGEMENT => Some(ChromeOsEnterpriseRequestOrigin::ClassManagement),
        REQUEST_ORIGIN_ENTERPRISE_ADMIN => Some(ChromeOsEnterpriseRequestOrigin::EnterpriseAdmin),
        REQUEST_ORIGIN_UKNOWN => Some(ChromeOsEnterpriseRequestOrigin::Unknown),
        _ => None,
    }
}

/// `ConvertChromeOsEnterpriseRequestOriginToString`: the text that is stored
/// for an origin.
fn convert_chrome_os_enterprise_request_origin_to_string(
    request_origin: ChromeOsEnterpriseRequestOrigin,
) -> &'static str {
    match request_origin {
        ChromeOsEnterpriseRequestOrigin::ClassManagement => REQUEST_ORIGIN_CLASS_MANAGEMENT,
        ChromeOsEnterpriseRequestOrigin::EnterpriseAdmin => REQUEST_ORIGIN_ENTERPRISE_ADMIN,
        ChromeOsEnterpriseRequestOrigin::Unknown => REQUEST_ORIGIN_UKNOWN,
    }
}

/// `GetRequestOriginOrDefault`: the origin for `input_request_origin`, or
/// `default_request_origin` when there is no input.
fn get_request_origin_or_default(
    input_request_origin: Option<&str>,
    default_request_origin: ChromeOsEnterpriseRequestOrigin,
) -> ChromeOsEnterpriseRequestOrigin {
    input_request_origin
        .and_then(convert_string_to_chrome_os_enterprise_request_origin)
        .unwrap_or(default_request_origin)
}

/// `ConvertStringToChromeOsEnterpriseAudioPlayback`. Gives `None` for text that
/// is not a known playback setting. See
/// [`convert_string_to_chrome_os_enterprise_request_origin`] for that case.
fn convert_string_to_chrome_os_enterprise_audio_playback(
    audio_playback: &str,
) -> Option<ChromeOsEnterpriseAudioPlayback> {
    match audio_playback {
        AUDIO_PLAYBACK_LOCAL_ONLY => Some(ChromeOsEnterpriseAudioPlayback::LocalOnly),
        AUDIO_PLAYBACK_REMOTE_AND_LOCAL => Some(ChromeOsEnterpriseAudioPlayback::RemoteAndLocal),
        AUDIO_PLAYBACK_REMOTE_ONLY => Some(ChromeOsEnterpriseAudioPlayback::RemoteOnly),
        AUDIO_PLAYBACK_UNKNOWN => Some(ChromeOsEnterpriseAudioPlayback::Unknown),
        _ => None,
    }
}

/// `GetAudioPlaybackOrDefault`: the playback setting for
/// `input_audio_playback`, or `default_audio_playback` when there is no input.
fn get_audio_playback_or_default(
    input_audio_playback: Option<&str>,
    default_audio_playback: ChromeOsEnterpriseAudioPlayback,
) -> ChromeOsEnterpriseAudioPlayback {
    input_audio_playback
        .and_then(convert_string_to_chrome_os_enterprise_audio_playback)
        .unwrap_or(default_audio_playback)
}

/// `FindBool`: the boolean stored under `key`, or `None` when the key is
/// missing or the value is not a boolean.
fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    dict.get(key).and_then(Value::as_bool)
}

/// `FindStr`: the text stored under `key`, or `None` when the key is missing or
/// the value is not a string.
fn find_str<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

impl ChromeOsEnterpriseParams {
    /// `ChromeOsEnterpriseParams::FromDict`: reads every key. A key that is
    /// missing or has the wrong type keeps its default.
    pub fn from_dict(dict: &Dict) -> Self {
        let mut params = Self {
            suppress_user_dialogs: find_bool(dict, SUPPRESS_USER_DIALOGS).unwrap_or(false),
            suppress_notifications: find_bool(dict, SUPPRESS_NOTIFICATIONS).unwrap_or(false),
            terminate_upon_input: find_bool(dict, TERMINATE_UPON_INPUT).unwrap_or(false),
            curtain_local_user_session: find_bool(dict, CURTAIN_LOCAL_USER_SESSION)
                .unwrap_or(false),
            maximum_session_duration: value_ptr_to_time_delta(dict.get(MAXIMUM_SESSION_DURATION))
                .unwrap_or(TimeDelta::ZERO),
            allow_remote_input: find_bool(dict, ALLOW_REMOTE_INPUT).unwrap_or(true),
            allow_clipboard_sync: find_bool(dict, ALLOW_CLIPBOARD_SYNC).unwrap_or(true),
            show_troubleshooting_tools: find_bool(dict, SHOW_TROUBLESHOOTING_TOOLS)
                .unwrap_or(false),
            allow_troubleshooting_tools: find_bool(dict, ALLOW_TROUBLESHOOTING_TOOLS)
                .unwrap_or(false),
            allow_reconnections: find_bool(dict, ALLOW_RECONNECTIONS).unwrap_or(false),
            allow_file_transfer: find_bool(dict, ALLOW_FILE_TRANSFER).unwrap_or(false),
            connection_dialog_required: find_bool(dict, CONNECTION_DIALOG_REQUIRED)
                .unwrap_or(false),
            ..Self::default()
        };
        params.request_origin = get_request_origin_or_default(
            find_str(dict, CHROME_OS_ENTERPRISE_REQUEST_ORIGIN),
            // default_request_origin
            ChromeOsEnterpriseRequestOrigin::EnterpriseAdmin,
        );
        params.audio_playback = get_audio_playback_or_default(
            find_str(dict, CHROME_OS_ENTERPRISE_AUDIO_PLAYBACK),
            // default_audio_playback
            ChromeOsEnterpriseAudioPlayback::LocalOnly,
        );
        params.connection_auto_accept_timeout =
            value_ptr_to_time_delta(dict.get(CONNECTION_AUTO_ACCEPT_TIMEOUT))
                .unwrap_or(TimeDelta::ZERO);
        params
    }

    /// `ChromeOsEnterpriseParams::ToDict`: writes every key. The durations are
    /// stored as strings of microseconds, and the enums as their text.
    pub fn to_dict(&self) -> Dict {
        let entries = [
            (
                SUPPRESS_USER_DIALOGS,
                Value::Bool(self.suppress_user_dialogs),
            ),
            (
                SUPPRESS_NOTIFICATIONS,
                Value::Bool(self.suppress_notifications),
            ),
            (TERMINATE_UPON_INPUT, Value::Bool(self.terminate_upon_input)),
            (
                CURTAIN_LOCAL_USER_SESSION,
                Value::Bool(self.curtain_local_user_session),
            ),
            (
                MAXIMUM_SESSION_DURATION,
                time_delta_to_value(self.maximum_session_duration),
            ),
            (ALLOW_REMOTE_INPUT, Value::Bool(self.allow_remote_input)),
            (ALLOW_CLIPBOARD_SYNC, Value::Bool(self.allow_clipboard_sync)),
            (
                SHOW_TROUBLESHOOTING_TOOLS,
                Value::Bool(self.show_troubleshooting_tools),
            ),
            (
                ALLOW_TROUBLESHOOTING_TOOLS,
                Value::Bool(self.allow_troubleshooting_tools),
            ),
            (ALLOW_RECONNECTIONS, Value::Bool(self.allow_reconnections)),
            (ALLOW_FILE_TRANSFER, Value::Bool(self.allow_file_transfer)),
            (
                CONNECTION_DIALOG_REQUIRED,
                Value::Bool(self.connection_dialog_required),
            ),
            (
                CHROME_OS_ENTERPRISE_REQUEST_ORIGIN,
                Value::from(convert_chrome_os_enterprise_request_origin_to_string(
                    self.request_origin,
                )),
            ),
            (
                CHROME_OS_ENTERPRISE_AUDIO_PLAYBACK,
                Value::from(convert_chrome_os_enterprise_audio_playback_to_string(
                    self.audio_playback,
                )),
            ),
            (
                CONNECTION_AUTO_ACCEPT_TIMEOUT,
                time_delta_to_value(self.connection_auto_accept_timeout),
            ),
        ];
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict_with(entries: &[(&str, Value)]) -> Dict {
        entries
            .iter()
            .map(|(key, value)| (key.to_string(), value.clone()))
            .collect()
    }

    #[test]
    fn default_values_match_the_cpp_initializers() {
        let params = ChromeOsEnterpriseParams::default();
        assert!(!params.suppress_user_dialogs);
        assert!(!params.suppress_notifications);
        assert!(!params.terminate_upon_input);
        assert!(!params.curtain_local_user_session);
        assert_eq!(params.maximum_session_duration, TimeDelta::ZERO);
        assert!(params.allow_remote_input);
        assert!(params.allow_clipboard_sync);
        assert!(!params.show_troubleshooting_tools);
        assert!(!params.allow_troubleshooting_tools);
        assert!(!params.allow_reconnections);
        assert!(!params.allow_file_transfer);
        assert!(!params.connection_dialog_required);
        assert_eq!(
            params.request_origin,
            ChromeOsEnterpriseRequestOrigin::Unknown
        );
        assert_eq!(
            params.audio_playback,
            ChromeOsEnterpriseAudioPlayback::Unknown
        );
        assert_eq!(params.connection_auto_accept_timeout, TimeDelta::ZERO);
    }

    #[test]
    fn empty_dict_gives_the_from_dict_defaults() {
        let params = ChromeOsEnterpriseParams::from_dict(&Dict::new());
        assert!(params.allow_remote_input);
        assert!(params.allow_clipboard_sync);
        assert!(!params.suppress_user_dialogs);
        assert_eq!(
            params.request_origin,
            ChromeOsEnterpriseRequestOrigin::EnterpriseAdmin
        );
        assert_eq!(
            params.audio_playback,
            ChromeOsEnterpriseAudioPlayback::LocalOnly
        );
        assert_eq!(params.maximum_session_duration, TimeDelta::ZERO);
        assert_eq!(params.connection_auto_accept_timeout, TimeDelta::ZERO);
    }

    #[test]
    fn reads_every_key() {
        let dict = dict_with(&[
            (SUPPRESS_USER_DIALOGS, Value::Bool(true)),
            (SUPPRESS_NOTIFICATIONS, Value::Bool(true)),
            (TERMINATE_UPON_INPUT, Value::Bool(true)),
            (CURTAIN_LOCAL_USER_SESSION, Value::Bool(true)),
            (MAXIMUM_SESSION_DURATION, Value::from("60000000")),
            (ALLOW_REMOTE_INPUT, Value::Bool(false)),
            (ALLOW_CLIPBOARD_SYNC, Value::Bool(false)),
            (SHOW_TROUBLESHOOTING_TOOLS, Value::Bool(true)),
            (ALLOW_TROUBLESHOOTING_TOOLS, Value::Bool(true)),
            (ALLOW_RECONNECTIONS, Value::Bool(true)),
            (ALLOW_FILE_TRANSFER, Value::Bool(true)),
            (CONNECTION_DIALOG_REQUIRED, Value::Bool(true)),
            (
                CHROME_OS_ENTERPRISE_REQUEST_ORIGIN,
                Value::from("classManagement"),
            ),
            (
                CHROME_OS_ENTERPRISE_AUDIO_PLAYBACK,
                Value::from("remoteAndLocal"),
            ),
            (CONNECTION_AUTO_ACCEPT_TIMEOUT, Value::from("15000000")),
        ]);
        let params = ChromeOsEnterpriseParams::from_dict(&dict);
        assert!(params.suppress_user_dialogs);
        assert!(params.suppress_notifications);
        assert!(params.terminate_upon_input);
        assert!(params.curtain_local_user_session);
        assert_eq!(params.maximum_session_duration, TimeDelta::from_secs(60));
        assert!(!params.allow_remote_input);
        assert!(!params.allow_clipboard_sync);
        assert!(params.show_troubleshooting_tools);
        assert!(params.allow_troubleshooting_tools);
        assert!(params.allow_reconnections);
        assert!(params.allow_file_transfer);
        assert!(params.connection_dialog_required);
        assert_eq!(
            params.request_origin,
            ChromeOsEnterpriseRequestOrigin::ClassManagement
        );
        assert_eq!(
            params.audio_playback,
            ChromeOsEnterpriseAudioPlayback::RemoteAndLocal
        );
        assert_eq!(
            params.connection_auto_accept_timeout,
            TimeDelta::from_secs(15)
        );
    }

    #[test]
    fn wrong_types_keep_the_defaults() {
        let dict = dict_with(&[
            (SUPPRESS_USER_DIALOGS, Value::from("true")),
            (ALLOW_REMOTE_INPUT, Value::Int(0)),
            (MAXIMUM_SESSION_DURATION, Value::Bool(true)),
            (CONNECTION_AUTO_ACCEPT_TIMEOUT, Value::from("not a number")),
            (CHROME_OS_ENTERPRISE_REQUEST_ORIGIN, Value::Bool(false)),
            (CHROME_OS_ENTERPRISE_AUDIO_PLAYBACK, Value::Int(1)),
        ]);
        let params = ChromeOsEnterpriseParams::from_dict(&dict);
        assert!(!params.suppress_user_dialogs);
        assert!(params.allow_remote_input);
        assert_eq!(params.maximum_session_duration, TimeDelta::ZERO);
        assert_eq!(params.connection_auto_accept_timeout, TimeDelta::ZERO);
        assert_eq!(
            params.request_origin,
            ChromeOsEnterpriseRequestOrigin::EnterpriseAdmin
        );
        assert_eq!(
            params.audio_playback,
            ChromeOsEnterpriseAudioPlayback::LocalOnly
        );
    }

    #[test]
    fn unknown_text_gives_the_default() {
        // The C++ code reaches NOTREACHED() for this text. The port uses the
        // default, as the crate documentation says.
        let dict = dict_with(&[
            (
                CHROME_OS_ENTERPRISE_REQUEST_ORIGIN,
                Value::from("somebodyElse"),
            ),
            (CHROME_OS_ENTERPRISE_AUDIO_PLAYBACK, Value::from("sideways")),
        ]);
        let params = ChromeOsEnterpriseParams::from_dict(&dict);
        assert_eq!(
            params.request_origin,
            ChromeOsEnterpriseRequestOrigin::EnterpriseAdmin
        );
        assert_eq!(
            params.audio_playback,
            ChromeOsEnterpriseAudioPlayback::LocalOnly
        );
    }

    #[test]
    fn to_dict_writes_the_stored_text() {
        let params = ChromeOsEnterpriseParams {
            maximum_session_duration: TimeDelta::from_secs(60),
            request_origin: ChromeOsEnterpriseRequestOrigin::Unknown,
            audio_playback: ChromeOsEnterpriseAudioPlayback::RemoteOnly,
            connection_auto_accept_timeout: TimeDelta::from_micros(1_500),
            ..ChromeOsEnterpriseParams::default()
        };
        let dict = params.to_dict();
        assert_eq!(dict.len(), 15);
        assert_eq!(
            dict.get(MAXIMUM_SESSION_DURATION),
            Some(&Value::from("60000000"))
        );
        assert_eq!(
            dict.get(CONNECTION_AUTO_ACCEPT_TIMEOUT),
            Some(&Value::from("1500"))
        );
        assert_eq!(
            dict.get(CHROME_OS_ENTERPRISE_REQUEST_ORIGIN),
            Some(&Value::from("requestOriginUnknown"))
        );
        assert_eq!(
            dict.get(CHROME_OS_ENTERPRISE_AUDIO_PLAYBACK),
            Some(&Value::from("remoteOnly"))
        );
        assert_eq!(dict.get(ALLOW_REMOTE_INPUT), Some(&Value::Bool(true)));
    }

    #[test]
    fn round_trip_keeps_every_field() {
        let params = ChromeOsEnterpriseParams {
            suppress_user_dialogs: true,
            suppress_notifications: true,
            terminate_upon_input: true,
            curtain_local_user_session: true,
            maximum_session_duration: TimeDelta::from_micros(-7),
            allow_remote_input: false,
            allow_clipboard_sync: false,
            show_troubleshooting_tools: true,
            allow_troubleshooting_tools: true,
            allow_reconnections: true,
            allow_file_transfer: true,
            connection_dialog_required: true,
            request_origin: ChromeOsEnterpriseRequestOrigin::EnterpriseAdmin,
            audio_playback: ChromeOsEnterpriseAudioPlayback::LocalOnly,
            connection_auto_accept_timeout: TimeDelta::from_secs(3600),
        };
        assert_eq!(
            ChromeOsEnterpriseParams::from_dict(&params.to_dict()),
            params
        );
    }

    #[test]
    fn enum_text_conversions() {
        for (origin, text) in [
            (
                ChromeOsEnterpriseRequestOrigin::Unknown,
                "requestOriginUnknown",
            ),
            (
                ChromeOsEnterpriseRequestOrigin::EnterpriseAdmin,
                "enterpriseAdmin",
            ),
            (
                ChromeOsEnterpriseRequestOrigin::ClassManagement,
                "classManagement",
            ),
        ] {
            assert_eq!(
                convert_chrome_os_enterprise_request_origin_to_string(origin),
                text
            );
            assert_eq!(
                convert_string_to_chrome_os_enterprise_request_origin(text),
                Some(origin)
            );
        }
        for (playback, text) in [
            (
                ChromeOsEnterpriseAudioPlayback::Unknown,
                "audioPlaybackUnknown",
            ),
            (ChromeOsEnterpriseAudioPlayback::LocalOnly, "localOnly"),
            (
                ChromeOsEnterpriseAudioPlayback::RemoteAndLocal,
                "remoteAndLocal",
            ),
            (ChromeOsEnterpriseAudioPlayback::RemoteOnly, "remoteOnly"),
        ] {
            assert_eq!(
                convert_chrome_os_enterprise_audio_playback_to_string(playback),
                text
            );
            assert_eq!(
                convert_string_to_chrome_os_enterprise_audio_playback(text),
                Some(playback)
            );
        }
        assert_eq!(
            convert_string_to_chrome_os_enterprise_request_origin("Unknown"),
            None
        );
        assert_eq!(
            convert_string_to_chrome_os_enterprise_audio_playback("LocalOnly"),
            None
        );
    }

    #[test]
    fn getters_use_the_default_without_input() {
        assert_eq!(
            get_request_origin_or_default(None, ChromeOsEnterpriseRequestOrigin::ClassManagement),
            ChromeOsEnterpriseRequestOrigin::ClassManagement
        );
        assert_eq!(
            get_audio_playback_or_default(None, ChromeOsEnterpriseAudioPlayback::RemoteOnly),
            ChromeOsEnterpriseAudioPlayback::RemoteOnly
        );
        assert_eq!(
            get_request_origin_or_default(
                Some("enterpriseAdmin"),
                ChromeOsEnterpriseRequestOrigin::Unknown
            ),
            ChromeOsEnterpriseRequestOrigin::EnterpriseAdmin
        );
    }
}
