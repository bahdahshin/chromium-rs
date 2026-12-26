// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tells whether the desktop session is remote or local. Ports
//! `remoting/host/webauthn/desktop_session_type_util.{h,cc}`.

use std::sync::OnceLock;

use remoting_base_s1::constants::CHROME_REMOTE_DESKTOP_SESSION_ENV_VAR;

/// The kind of the current desktop session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopSessionType {
    /// The current desktop session may be used remotely or locally, or we don't
    /// have information about it.
    Unspecified,
    /// The current desktop session can only be used remotely. E.g. a dedicated
    /// remote session, or the device is a VM.
    RemoteOnly,
    /// The current desktop session can only be used locally. E.g. a dedicated
    /// local session.
    LocalOnly,
}

/// Decides the session type from the environment variables. Currently on
/// Linux, a desktop session is either remote-only or local-only. The former
/// has the environment variable while the latter doesn't.
///
/// `has_var` tells whether an environment variable is set. It is a parameter
/// so that the decision can be tested without changing the process environment.
pub fn get_desktop_session_type_internal(has_var: impl Fn(&str) -> bool) -> DesktopSessionType {
    if has_var(CHROME_REMOTE_DESKTOP_SESSION_ENV_VAR) {
        DesktopSessionType::RemoteOnly
    } else {
        DesktopSessionType::LocalOnly
    }
}

/// Returns the desktop session type. On Linux the answer is computed once from
/// the process environment and kept for the rest of the process, as the C++
/// function does with a static local. On other systems it is unspecified.
pub fn get_desktop_session_type() -> DesktopSessionType {
    static DESKTOP_SESSION_TYPE: OnceLock<DesktopSessionType> = OnceLock::new();
    *DESKTOP_SESSION_TYPE.get_or_init(|| {
        if cfg!(target_os = "linux") {
            get_desktop_session_type_internal(|name| std::env::var_os(name).is_some())
        } else {
            DesktopSessionType::Unspecified
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variable_set_means_remote_only() {
        assert_eq!(
            get_desktop_session_type_internal(|name| name == CHROME_REMOTE_DESKTOP_SESSION_ENV_VAR),
            DesktopSessionType::RemoteOnly
        );
    }

    #[test]
    fn variable_unset_means_local_only() {
        assert_eq!(
            get_desktop_session_type_internal(|_| false),
            DesktopSessionType::LocalOnly
        );
    }
}
