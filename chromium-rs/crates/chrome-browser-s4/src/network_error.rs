// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/login/screens/network_error.{h,cc}`: the
//! states and reasons of the network error screen of the ChromeOS login.

use std::fmt;

/// `NetworkError::UIState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UiState {
    #[default]
    Unknown = 0,
    Update,
    Signin,
    KioskMode,
    AutoEnrollmentError,
}

/// `NetworkError::ErrorState`. The states above `None` are logged to
/// histograms, so `None` keeps its place. `KioskOnline` is not an error and is
/// not reported in histograms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ErrorState {
    #[default]
    Unknown = 0,
    Portal,
    Offline,
    Proxy,
    LoadingTimeout,
    None,
    KioskOnline,
}

/// `NetworkError::ErrorReason`. Value 5 was `ERROR_REASON_PORTAL_DETECTED`,
/// which is deprecated and has no variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorReason {
    ProxyAuthCancelled = 0,
    ProxyAuthSupplied = 1,
    ProxyConnectionFailed = 2,
    ProxyConfigChanged = 3,
    LoadingTimeout = 4,
    /// Reason for a case when default network has changed.
    NetworkStateChanged = 6,
    /// Reason for a case when JS side requires error screen update.
    Update = 7,
    FrameError = 8,
    /// Used as an "uninitialized" state for cases when limiting number of
    /// GAIA reloads due to a single network error reason.
    None = 9,
}

impl ErrorReason {
    /// `NetworkError::ErrorReasonString`.
    ///
    /// # Panics
    ///
    /// Panics for [`ErrorReason::None`], which has no string, as the C++
    /// `NOTREACHED()` does.
    pub fn error_reason_string(self) -> &'static str {
        match self {
            ErrorReason::ProxyAuthCancelled => "proxy auth cancelled",
            ErrorReason::ProxyAuthSupplied => "proxy auth supplied",
            ErrorReason::ProxyConnectionFailed => "proxy connection failed",
            ErrorReason::ProxyConfigChanged => "proxy config changed",
            ErrorReason::LoadingTimeout => "loading timeout",
            ErrorReason::NetworkStateChanged => "network state changed",
            ErrorReason::Update => "update",
            ErrorReason::FrameError => "frame error",
            ErrorReason::None => panic!("NetworkError::ErrorReasonString: ERROR_REASON_NONE"),
        }
    }
}

impl fmt::Display for UiState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            UiState::Unknown => "Unknown",
            UiState::Update => "Update",
            UiState::Signin => "Signin",
            UiState::KioskMode => "Kiosk",
            UiState::AutoEnrollmentError => "Enrollment",
        };
        f.write_str(text)
    }
}

impl fmt::Display for ErrorState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            ErrorState::Unknown => "Unknown",
            ErrorState::Portal => "Portal",
            ErrorState::Offline => "Offline",
            ErrorState::Proxy => "Proxy",
            ErrorState::LoadingTimeout => "Timeout",
            ErrorState::None => "None",
            ErrorState::KioskOnline => "Kiosk online",
        };
        f.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_reason_strings() {
        assert_eq!(
            ErrorReason::ProxyAuthCancelled.error_reason_string(),
            "proxy auth cancelled"
        );
        assert_eq!(
            ErrorReason::ProxyAuthSupplied.error_reason_string(),
            "proxy auth supplied"
        );
        assert_eq!(
            ErrorReason::ProxyConnectionFailed.error_reason_string(),
            "proxy connection failed"
        );
        assert_eq!(
            ErrorReason::ProxyConfigChanged.error_reason_string(),
            "proxy config changed"
        );
        assert_eq!(
            ErrorReason::LoadingTimeout.error_reason_string(),
            "loading timeout"
        );
        assert_eq!(
            ErrorReason::NetworkStateChanged.error_reason_string(),
            "network state changed"
        );
        assert_eq!(ErrorReason::Update.error_reason_string(), "update");
        assert_eq!(ErrorReason::FrameError.error_reason_string(), "frame error");
    }

    #[test]
    #[should_panic]
    fn error_reason_none_has_no_string() {
        let _ = ErrorReason::None.error_reason_string();
    }

    #[test]
    fn ui_state_text() {
        assert_eq!(UiState::Unknown.to_string(), "Unknown");
        assert_eq!(UiState::Update.to_string(), "Update");
        assert_eq!(UiState::Signin.to_string(), "Signin");
        assert_eq!(UiState::KioskMode.to_string(), "Kiosk");
        assert_eq!(UiState::AutoEnrollmentError.to_string(), "Enrollment");
    }

    #[test]
    fn error_state_text() {
        assert_eq!(ErrorState::Unknown.to_string(), "Unknown");
        assert_eq!(ErrorState::Portal.to_string(), "Portal");
        assert_eq!(ErrorState::Offline.to_string(), "Offline");
        assert_eq!(ErrorState::Proxy.to_string(), "Proxy");
        assert_eq!(ErrorState::LoadingTimeout.to_string(), "Timeout");
        assert_eq!(ErrorState::None.to_string(), "None");
        assert_eq!(ErrorState::KioskOnline.to_string(), "Kiosk online");
    }
}
