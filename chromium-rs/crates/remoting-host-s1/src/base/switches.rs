// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Command-line switch and process type names. Ports
//! `remoting/host/base/switches.{h,cc}`.
//!
//! Only the names that are compiled for Linux and ChromeOS are here. The
//! Windows names (`kEvaluateD3D`, `kEvaluate3dDisplayMode`,
//! `kSetUpUrlForwarderSwitchName`, `kCrashpadHandlerPipe`,
//! `kUsePeerConnectionProcessSwitch`) and the Apple names
//! (`kCheckPermissionSwitchName`, `kCheckAccessibilityPermissionSwitchName`,
//! `kCheckScreenRecordingPermissionSwitchName`,
//! `kListAudioDevicesSwitchName`) are not ported.

pub const ELEVATE_SWITCH_NAME: &str = "elevate";
pub const HELP_SWITCH_NAME: &str = "help";
pub const PROCESS_TYPE_SWITCH_NAME: &str = "type";
pub const QUESTION_SWITCH_NAME: &str = "?";
pub const VERSION_SWITCH_NAME: &str = "version";

pub const PROCESS_TYPE_CONTROLLER: &str = "controller";
pub const PROCESS_TYPE_DAEMON: &str = "daemon";
pub const PROCESS_TYPE_DESKTOP: &str = "desktop";
pub const PROCESS_TYPE_NETWORK: &str = "network";
pub const PROCESS_TYPE_PEER_CONNECTION: &str = "peer_connection";
pub const PROCESS_TYPE_SINGLE_PROCESS_HOST: &str = "single_process_host";
pub const PROCESS_TYPE_RDP_DESKTOP_SESSION: &str = "rdp_desktop_session";
pub const PROCESS_TYPE_EVALUATE_CAPABILITY: &str = "evaluate_capability";
pub const PROCESS_TYPE_FILE_CHOOSER: &str = "file_chooser";
pub const PROCESS_TYPE_URL_FORWARDER_CONFIGURATOR: &str = "url_forwarder_configurator";
/// Compiled for Linux and ChromeOS.
pub const PROCESS_TYPE_XSESSION_CHOOSER: &str = "xsession_chooser";

pub const EVALUATE_CAPABILITY_SWITCH_NAME: &str = "evaluate-type";

/// Compiled for Linux only.
pub const ENABLE_WTMPDB: &str = "enable-wtmpdb";
/// Compiled for Linux only.
pub const CRASHPAD_HANDLER_SOCKET_FD: &str = "crashpad-handler-socket-fd";
/// Compiled for Linux only.
pub const CRASHPAD_HANDLER_PID: &str = "crashpad-handler-pid";

pub const ENABLE_CORP_MESSAGING: &str = "enable-corp-messaging";

pub const PARENT_WINDOW_SWITCH_NAME: &str = "parent-window";
pub const INPUT_SWITCH_NAME: &str = "input";
pub const OUTPUT_SWITCH_NAME: &str = "output";
pub const MOJO_PIPE_TOKEN: &str = "mojo-pipe-token";

pub const AGENT_STATUS_SWITCH_NAME: &str = "agent-status";
pub const TERMINAL_ID_SWITCH_NAME: &str = "terminal-id";
pub const TERMINAL_TITLE_SWITCH_NAME: &str = "terminal-title";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_have_the_cpp_values() {
        assert_eq!(ELEVATE_SWITCH_NAME, "elevate");
        assert_eq!(PROCESS_TYPE_SWITCH_NAME, "type");
        assert_eq!(EVALUATE_CAPABILITY_SWITCH_NAME, "evaluate-type");
        assert_eq!(PROCESS_TYPE_XSESSION_CHOOSER, "xsession_chooser");
        assert_eq!(MOJO_PIPE_TOKEN, "mojo-pipe-token");
        assert_eq!(TERMINAL_TITLE_SWITCH_NAME, "terminal-title");
    }
}
