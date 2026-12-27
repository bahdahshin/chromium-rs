// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/api/messaging/native_message_host.{h,cc}`: the
//! interface of a native messaging host, its client, and the error strings.
//!
//! `NativeMessageHost::Create` is not ported. See the crate documentation.

use std::rc::Rc;

use crate::SingleThreadTaskRunner;

/// `NativeMessageHost::kFailedToStartError`.
pub const K_FAILED_TO_START_ERROR: &str = "Failed to start native messaging host.";
/// `NativeMessageHost::kInvalidNameError`.
pub const K_INVALID_NAME_ERROR: &str = "Invalid native messaging host name specified.";
/// `NativeMessageHost::kNativeHostExited`.
pub const K_NATIVE_HOST_EXITED: &str = "Native host has exited.";
/// `NativeMessageHost::kNotFoundError`.
pub const K_NOT_FOUND_ERROR: &str = "Specified native messaging host not found.";
/// `NativeMessageHost::kForbiddenError`.
pub const K_FORBIDDEN_ERROR: &str = "Access to the specified native messaging host is forbidden.";
/// `NativeMessageHost::kHostInputOutputError`.
pub const K_HOST_INPUT_OUTPUT_ERROR: &str =
    "Error when communicating with the native messaging host.";

/// `NativeMessageHost::Client`. The callbacks run on the UI thread.
pub trait Client {
    /// Called when the native host sends a message.
    fn post_message_from_native_host(&self, message: &[u8]);
    /// Called when the channel to the native host must be closed.
    fn close_channel(&self, error_message: &str);
}

/// `extensions::NativeMessageHost`.
pub trait NativeMessageHost {
    /// Called when a message is received from `MessageService` (Chrome).
    fn on_message(&mut self, message: &[u8]);

    /// Sets the client to start receiving messages from the native host.
    fn start(&mut self, client: Rc<dyn Client>);

    /// The task runner that the host runs on. The client should only call
    /// `on_message` on this task runner.
    fn task_runner(&self) -> Rc<dyn SingleThreadTaskRunner>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_strings_match_cpp() {
        assert_eq!(
            K_FAILED_TO_START_ERROR,
            "Failed to start native messaging host."
        );
        assert_eq!(
            K_INVALID_NAME_ERROR,
            "Invalid native messaging host name specified."
        );
        assert_eq!(K_NATIVE_HOST_EXITED, "Native host has exited.");
        assert_eq!(
            K_NOT_FOUND_ERROR,
            "Specified native messaging host not found."
        );
        assert_eq!(
            K_FORBIDDEN_ERROR,
            "Access to the specified native messaging host is forbidden."
        );
        assert_eq!(
            K_HOST_INPUT_OUTPUT_ERROR,
            "Error when communicating with the native messaging host."
        );
    }
}
