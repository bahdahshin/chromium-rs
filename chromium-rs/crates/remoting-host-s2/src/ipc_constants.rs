// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/ipc_constants.{h,cc}`, for Linux.
//!
//! `mojo::NamedPlatformChannel::ServerName` is the socket path on Linux, so it
//! is a `PathBuf` here. The debug names are used when the C++ `NDEBUG` is not
//! defined, which is `cfg!(debug_assertions)` here.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::OnceLock;

use remoting_base_s1::file_path_util_linux::{get_per_user_config_relative_dir, get_var_lib_dir};

/// `mojo::NamedPlatformChannel::ServerName` on Linux.
pub type ServerName = PathBuf;

/// Name of the host process binary (`kHostBinaryName`).
pub const HOST_BINARY_NAME: &str = "remoting_host";

/// Message pipe ID used for `LoginSessionReporter` (`kLoginSessionReporterMessagePipeId`).
pub const LOGIN_SESSION_REPORTER_MESSAGE_PIPE_ID: &str = "login-session-reporter";

/// Message pipe ID used for `LoginSessionInfo` (`kLoginSessionServerMessagePipeId`).
pub const LOGIN_SESSION_SERVER_MESSAGE_PIPE_ID: &str = "login-session-server";

/// `kChromotingHostServicesIpcName`.
const CHROMOTING_HOST_SERVICES_IPC_NAME: &str = if cfg!(debug_assertions) {
    "chromoting.host_services_debug_mojo_ipc"
} else {
    "chromoting.host_services_mojo_ipc"
};

/// `kLoginSessionReporterIpcName`.
const LOGIN_SESSION_REPORTER_IPC_NAME: &str = if cfg!(debug_assertions) {
    "chromoting.login_session_reporter_debug_mojo_ipc"
} else {
    "chromoting.login_session_reporter_mojo_ipc"
};

/// `kLoginSessionServerIpcName`.
const LOGIN_SESSION_SERVER_IPC_NAME: &str = if cfg!(debug_assertions) {
    "chromoting.login_session_server_debug_mojo_ipc"
} else {
    "chromoting.login_session_server_mojo_ipc"
};

/// `GetServerName`: the server name in the var/lib directory.
fn get_server_name(name: &str) -> ServerName {
    get_var_lib_dir().join(name)
}

/// `base::nix::GetXDGDirectory`: the value of the variable if it is set and not
/// empty, else `fallback_dir` under the home directory.
fn get_xdg_directory(env_name: &str, fallback_dir: &str) -> PathBuf {
    xdg_directory_from(
        std::env::var_os(env_name).as_deref(),
        std::env::var_os("HOME").as_deref(),
        std::env::var_os("TMPDIR").as_deref(),
        fallback_dir,
    )
}

/// The pure part of [`get_xdg_directory`]. `env_value`, `home` and `tmpdir` are
/// the values of `XDG_RUNTIME_DIR`-style variable, `HOME` and `TMPDIR`.
///
/// Like `base::GetHomeDir()` on Linux, an empty or missing `HOME` falls back to
/// `TMPDIR` if that is set and not empty, and otherwise to `/tmp`.
fn xdg_directory_from(
    env_value: Option<&OsStr>,
    home: Option<&OsStr>,
    tmpdir: Option<&OsStr>,
    fallback_dir: &str,
) -> PathBuf {
    match env_value {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => {
            let home_dir = match (home, tmpdir) {
                (Some(home), _) if !home.is_empty() => PathBuf::from(home),
                (_, Some(tmp)) if !tmp.is_empty() => PathBuf::from(tmp),
                _ => PathBuf::from("/tmp"),
            };
            home_dir.join(fallback_dir)
        }
    }
}

/// Returns the server name for chromoting host services.
pub fn get_chromoting_host_services_server_name() -> &'static ServerName {
    static NAME: OnceLock<ServerName> = OnceLock::new();
    NAME.get_or_init(|| get_server_name(CHROMOTING_HOST_SERVICES_IPC_NAME))
}

/// Returns the server name for the legacy single-process Linux host. That host
/// runs as the login user, so its socket is in the user's `XDG_RUNTIME_DIR`.
pub fn get_legacy_chromoting_host_services_server_name() -> &'static ServerName {
    static NAME: OnceLock<ServerName> = OnceLock::new();
    NAME.get_or_init(|| {
        let relative_dir = get_per_user_config_relative_dir();
        let fallback = relative_dir.to_string_lossy();
        get_xdg_directory("XDG_RUNTIME_DIR", &fallback).join(CHROMOTING_HOST_SERVICES_IPC_NAME)
    })
}

/// Returns the server name for the login session reporter.
pub fn get_login_session_reporter_server_name() -> &'static ServerName {
    static NAME: OnceLock<ServerName> = OnceLock::new();
    NAME.get_or_init(|| get_server_name(LOGIN_SESSION_REPORTER_IPC_NAME))
}

/// Returns the server name for `LoginSessionServer`.
pub fn get_login_session_server_name() -> &'static ServerName {
    static NAME: OnceLock<ServerName> = OnceLock::new();
    NAME.get_or_init(|| get_server_name(LOGIN_SESSION_SERVER_IPC_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xdg_directory_uses_a_non_empty_variable() {
        let path = xdg_directory_from(
            Some(OsStr::new("/run/user/1000")),
            Some(OsStr::new("/home/u")),
            None,
            ".local/share",
        );
        assert_eq!(path, PathBuf::from("/run/user/1000"));
    }

    #[test]
    fn xdg_directory_falls_back_to_home_for_an_empty_variable() {
        let path = xdg_directory_from(
            Some(OsStr::new("")),
            Some(OsStr::new("/home/u")),
            Some(OsStr::new("/var/tmp")),
            ".config",
        );
        assert_eq!(path, PathBuf::from("/home/u/.config"));
    }

    #[test]
    fn xdg_directory_falls_back_to_tmpdir_when_home_is_empty() {
        let path = xdg_directory_from(
            None,
            Some(OsStr::new("")),
            Some(OsStr::new("/var/tmp")),
            ".config",
        );
        assert_eq!(path, PathBuf::from("/var/tmp/.config"));
        let path = xdg_directory_from(None, None, Some(OsStr::new("")), ".config");
        assert_eq!(path, PathBuf::from("/tmp/.config"));
    }

    #[test]
    fn xdg_directory_falls_back_to_tmp_without_home_or_tmpdir() {
        let path = xdg_directory_from(None, None, None, ".local/share");
        assert_eq!(path, PathBuf::from("/tmp/.local/share"));
    }
}
