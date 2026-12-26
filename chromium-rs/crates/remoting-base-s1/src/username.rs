// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Names of the users that run this process. Ports `remoting/base/username.{h,cc}`.

use crate::sys;

/// Returns the username of this process, or the empty string on error. The
/// name from `USER` or `LOGNAME` is used if its uid matches this process,
/// else the name of the process's uid.
pub fn get_username() -> String {
    let user_id = sys::getuid();
    for var in ["USER", "LOGNAME"] {
        let Some(username_from_env) = sys::getenv(var) else {
            continue;
        };
        let Some(entry) = sys::passwd_by_name(&username_from_env) else {
            continue;
        };
        if Some(entry.uid) != user_id {
            continue;
        }
        return entry.name;
    }
    // The method above failed, fall back to a simple id->name lookup.
    match user_id.and_then(sys::passwd_by_uid) {
        Some(entry) => entry.name,
        None => String::new(),
    }
}

/// The user that the network process runs as. Keep in sync with
/// `CRD_NETWORK_USER` in `remoting/host/installer/linux/debian/postinst`.
pub fn get_network_process_username() -> &'static str {
    "_crd_network"
}

/// The user that the peer connection process runs as. Keep in sync with
/// `CRD_PEER_CONNECTION_USER` in `remoting/host/installer/linux/debian/postinst`.
pub fn get_peer_connection_process_username() -> &'static str {
    "_crd_peer_connection"
}

/// The user that the Crashpad handler process runs as. Keep in sync with
/// `CRD_CRASHPAD_USER` in `remoting/host/installer/linux/debian/postinst`.
pub fn get_crashpad_process_username() -> &'static str {
    "_crd_crashpad"
}
