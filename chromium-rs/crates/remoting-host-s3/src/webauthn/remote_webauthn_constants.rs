// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/webauthn/remote_webauthn_constants.h` and `.cc`.

/// The name of the data channel for remote WebAuthn requests.
pub const REMOTE_WEBAUTHN_DATA_CHANNEL_NAME: &str = "remote-webauthn";
/// The message type that asks whether user verification is available.
pub const IS_UVPAA_MESSAGE_TYPE: &str = "isUvpaa";
/// The message type that asks for the state of the remote desktop.
pub const GET_REMOTE_STATE_MESSAGE_TYPE: &str = "getRemoteState";
/// The message type for a create request.
pub const CREATE_MESSAGE_TYPE: &str = "create";
/// The message type for a get request.
pub const GET_MESSAGE_TYPE: &str = "get";
/// The message type that cancels a request.
pub const CANCEL_MESSAGE_TYPE: &str = "cancel";
/// The message type that tells the host the client disconnected.
pub const CLIENT_DISCONNECTED_MESSAGE_TYPE: &str = "clientDisconnected";
/// The key of the availability in an isUvpaa response.
pub const IS_UVPAA_RESPONSE_IS_AVAILABLE_KEY: &str = "isAvailable";
/// The key of whether the desktop is remoted, in a getRemoteState response.
pub const GET_REMOTE_STATE_RESPONSE_IS_REMOTED_KEY: &str = "isRemoted";
/// The key of the desktop session type, in a getRemoteState response.
pub const GET_REMOTE_STATE_RESPONSE_DESKTOP_SESSION_TYPE_KEY: &str = "desktopSessionType";
/// The key of whether a cancel request was canceled, in a cancel response.
pub const CANCEL_RESPONSE_WAS_CANCELED_KEY: &str = "wasCanceled";
/// The key of the request data of a create request.
pub const CREATE_REQUEST_DATA_KEY: &str = "requestData";
/// The key of the response data of a create response.
pub const CREATE_RESPONSE_DATA_KEY: &str = "responseData";
/// The key of the request data of a get request.
pub const GET_REQUEST_DATA_KEY: &str = "requestData";
/// The key of the response data of a get response.
pub const GET_RESPONSE_DATA_KEY: &str = "responseData";
/// The key of the error in a WebAuthn response.
pub const WEB_AUTHN_ERROR_KEY: &str = "error";
/// The key of the error name in a WebAuthn error.
pub const WEB_AUTHN_ERROR_NAME_KEY: &str = "name";
/// The key of the error message in a WebAuthn error.
pub const WEB_AUTHN_ERROR_MESSAGE_KEY: &str = "message";

/// The prod security key extension ID.
const PROD_SECURITY_KEY_EXTENSION_ID: &str = "djjmngfglakhkhmgcfdmjalogilepkhd";
/// The prod companion extension ID.
const PROD_COMPANION_EXTENSION_ID: &str = "inomeogfingihgjfjlpeplalcfajhgai";
/// The dev security key extension ID. Only in builds with debug assertions.
#[cfg(debug_assertions)]
const DEV_SECURITY_KEY_EXTENSION_ID: &str = "kbapnajlciffffomeaphfpckfdcfopef";
/// The dev companion extension ID. Only in builds with debug assertions.
#[cfg(debug_assertions)]
const DEV_COMPANION_EXTENSION_ID: &str = "pbnaomcgbfiofkfobmlhmdobjchjkphi";

/// The extension IDs that may use remote WebAuthn. Debug builds also include
/// the dev IDs, so that a locally built host works with either extension. The
/// C++ tests `!defined(NDEBUG)`, which is `debug_assertions` here.
pub fn get_remote_web_authn_extension_ids() -> &'static [&'static str] {
    #[cfg(debug_assertions)]
    {
        const IDS: &[&str] = &[
            PROD_SECURITY_KEY_EXTENSION_ID,
            PROD_COMPANION_EXTENSION_ID,
            DEV_SECURITY_KEY_EXTENSION_ID,
            DEV_COMPANION_EXTENSION_ID,
        ];
        IDS
    }
    #[cfg(not(debug_assertions))]
    {
        const IDS: &[&str] = &[PROD_SECURITY_KEY_EXTENSION_ID, PROD_COMPANION_EXTENSION_ID];
        IDS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prod_extension_ids_are_listed() {
        let ids = get_remote_web_authn_extension_ids();
        assert!(ids.contains(&"djjmngfglakhkhmgcfdmjalogilepkhd"));
        assert!(ids.contains(&"inomeogfingihgjfjlpeplalcfajhgai"));
    }
}
