// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gl/egl_util.h` and `egl_util.cc`.
//!
//! The EGL error and debug-message numbers are written from the EGL and
//! EGL_KHR_debug specifications. The EGL headers are not in the source tree
//! this crate was ported from, so the numbers were not compared with them.

/// `EGL_SUCCESS`.
pub const EGL_SUCCESS: u32 = 0x3000;
/// `EGL_NOT_INITIALIZED`.
pub const EGL_NOT_INITIALIZED: u32 = 0x3001;
/// `EGL_BAD_ACCESS`.
pub const EGL_BAD_ACCESS: u32 = 0x3002;
/// `EGL_BAD_ALLOC`.
pub const EGL_BAD_ALLOC: u32 = 0x3003;
/// `EGL_BAD_ATTRIBUTE`.
pub const EGL_BAD_ATTRIBUTE: u32 = 0x3004;
/// `EGL_BAD_CONFIG`.
pub const EGL_BAD_CONFIG: u32 = 0x3005;
/// `EGL_BAD_CONTEXT`.
pub const EGL_BAD_CONTEXT: u32 = 0x3006;
/// `EGL_BAD_CURRENT_SURFACE`.
pub const EGL_BAD_CURRENT_SURFACE: u32 = 0x3007;
/// `EGL_BAD_DISPLAY`.
pub const EGL_BAD_DISPLAY: u32 = 0x3008;
/// `EGL_BAD_MATCH`.
pub const EGL_BAD_MATCH: u32 = 0x3009;
/// `EGL_BAD_NATIVE_PIXMAP`.
pub const EGL_BAD_NATIVE_PIXMAP: u32 = 0x300A;
/// `EGL_BAD_NATIVE_WINDOW`.
pub const EGL_BAD_NATIVE_WINDOW: u32 = 0x300B;
/// `EGL_BAD_PARAMETER`.
pub const EGL_BAD_PARAMETER: u32 = 0x300C;
/// `EGL_BAD_SURFACE`.
pub const EGL_BAD_SURFACE: u32 = 0x300D;
/// `EGL_CONTEXT_LOST`.
pub const EGL_CONTEXT_LOST: u32 = 0x300E;

/// `EGL_DEBUG_MSG_CRITICAL_KHR`.
pub const EGL_DEBUG_MSG_CRITICAL_KHR: i32 = 0x33B9;
/// `EGL_DEBUG_MSG_ERROR_KHR`.
pub const EGL_DEBUG_MSG_ERROR_KHR: i32 = 0x33BA;
/// `EGL_DEBUG_MSG_WARN_KHR`.
pub const EGL_DEBUG_MSG_WARN_KHR: i32 = 0x33BB;
/// `EGL_DEBUG_MSG_INFO_KHR`.
pub const EGL_DEBUG_MSG_INFO_KHR: i32 = 0x33BC;

/// `GetDebugMessageTypeString`.
fn get_debug_message_type_string(source: i32) -> &'static str {
    match source {
        EGL_DEBUG_MSG_CRITICAL_KHR => "Critical",
        EGL_DEBUG_MSG_ERROR_KHR => "Error",
        EGL_DEBUG_MSG_WARN_KHR => "Warning",
        EGL_DEBUG_MSG_INFO_KHR => "Info",
        _ => "UNKNOWN",
    }
}

/// `GetEGLErrorString`: the name of an EGL error code.
pub fn get_egl_error_string(error: u32) -> &'static str {
    match error {
        EGL_SUCCESS => "EGL_SUCCESS",
        EGL_NOT_INITIALIZED => "EGL_NOT_INITIALIZED",
        EGL_BAD_ACCESS => "EGL_BAD_ACCESS",
        EGL_BAD_ALLOC => "EGL_BAD_ALLOC",
        EGL_BAD_ATTRIBUTE => "EGL_BAD_ATTRIBUTE",
        EGL_BAD_CONFIG => "EGL_BAD_CONFIG",
        EGL_BAD_CONTEXT => "EGL_BAD_CONTEXT",
        EGL_BAD_CURRENT_SURFACE => "EGL_BAD_CURRENT_SURFACE",
        EGL_BAD_DISPLAY => "EGL_BAD_DISPLAY",
        EGL_BAD_MATCH => "EGL_BAD_MATCH",
        EGL_BAD_NATIVE_PIXMAP => "EGL_BAD_NATIVE_PIXMAP",
        EGL_BAD_NATIVE_WINDOW => "EGL_BAD_NATIVE_WINDOW",
        EGL_BAD_PARAMETER => "EGL_BAD_PARAMETER",
        EGL_BAD_SURFACE => "EGL_BAD_SURFACE",
        EGL_CONTEXT_LOST => "EGL_CONTEXT_LOST",
        _ => "UNKNOWN",
    }
}

/// `GetLastEGLErrorString`, with the error code given by the caller. The C++
/// function reads the code with `eglGetError()`.
pub fn get_last_egl_error_string(last_error: u32) -> &'static str {
    get_egl_error_string(last_error)
}

/// The text that `LogEGLDebugMessage` logs, and whether it is logged as an
/// error (`LOG(ERROR)`) or at debug level (`DVLOG(1)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EglDebugLog {
    pub message: String,
    pub is_error: bool,
}

/// The formatting part of `LogEGLDebugMessage`. The caller writes the result
/// to its log. The labels are the strings that were set for the thread and the
/// object. A label is added only if it is set.
pub fn format_egl_debug_message(
    message_type: i32,
    command: &str,
    thread_label: Option<&str>,
    object_label: Option<&str>,
    message: &str,
) -> EglDebugLog {
    let mut formatted = format!(
        "EGL Driver message ({}) {}: {}",
        get_debug_message_type_string(message_type),
        command,
        message
    );
    if let Some(label) = thread_label {
        formatted.push_str(" thread: ");
        formatted.push_str(label);
    }
    if let Some(label) = object_label {
        formatted.push_str(" object: ");
        formatted.push_str(label);
    }
    EglDebugLog {
        message: formatted,
        is_error: message_type == EGL_DEBUG_MSG_CRITICAL_KHR
            || message_type == EGL_DEBUG_MSG_ERROR_KHR,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_strings() {
        assert_eq!(get_egl_error_string(EGL_SUCCESS), "EGL_SUCCESS");
        assert_eq!(get_egl_error_string(EGL_CONTEXT_LOST), "EGL_CONTEXT_LOST");
        assert_eq!(get_egl_error_string(0x1234), "UNKNOWN");
        assert_eq!(get_last_egl_error_string(EGL_BAD_MATCH), "EGL_BAD_MATCH");
    }

    #[test]
    fn debug_message_without_labels() {
        let log = format_egl_debug_message(EGL_DEBUG_MSG_WARN_KHR, "eglFoo", None, None, "hi");
        assert_eq!(log.message, "EGL Driver message (Warning) eglFoo: hi");
        assert!(!log.is_error);
    }

    #[test]
    fn debug_message_with_labels_and_errors() {
        let log =
            format_egl_debug_message(EGL_DEBUG_MSG_ERROR_KHR, "eglBar", Some("t"), Some("o"), "m");
        assert_eq!(
            log.message,
            "EGL Driver message (Error) eglBar: m thread: t object: o"
        );
        assert!(log.is_error);
        let critical = format_egl_debug_message(EGL_DEBUG_MSG_CRITICAL_KHR, "c", None, None, "");
        assert!(critical.is_error);
        let unknown = format_egl_debug_message(0, "c", None, None, "");
        assert_eq!(unknown.message, "EGL Driver message (UNKNOWN) c: ");
        assert!(!unknown.is_error);
    }
}
