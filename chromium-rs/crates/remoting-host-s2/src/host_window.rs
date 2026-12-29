// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/host_window.{h,cc}`.
//!
//! The C++ override of `IsCaptureExclusionSupported()` is process-wide. Here it
//! is per thread, so that tests running on several threads do not change each
//! other's results.
//!
//! The `Create...Window()` functions are missing. On Linux the continue window
//! and the disconnect window are defined in `continue_window_linux.cc` and
//! `disconnect_window_linux.cc`, which no crate has. The auto-hiding disconnect
//! window and the privacy overlay are defined only for Windows.

use std::cell::Cell;
use std::rc::Weak;

/// A host-owned window: the continue window, the disconnect window, or the
/// privacy overlay. It is created by the platform.
pub trait HostWindow {
    /// The `ClientSessionControl` class, which is not in any crate.
    type ClientSessionControl: ?Sized;

    /// Starts the UI state machine. `client_session_control` is used to notify
    /// the caller about the local user's actions.
    fn start(&mut self, client_session_control: Weak<Self::ClientSessionControl>);
}

/// `CaptureExclusionOverride`: the value of the test override.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureExclusionOverride {
    Unset,
    Unsupported,
    Supported,
}

thread_local! {
    /// `g_capture_exclusion_supported_for_testing`.
    static CAPTURE_EXCLUSION_OVERRIDE: Cell<CaptureExclusionOverride> =
        const { Cell::new(CaptureExclusionOverride::Unset) };
}

/// Returns true if the host OS or environment supports excluding a host-owned
/// window from the desktop capture stream. On Linux this is always false,
/// unless a test has overridden it.
pub fn is_capture_exclusion_supported() -> bool {
    match CAPTURE_EXCLUSION_OVERRIDE.with(Cell::get) {
        CaptureExclusionOverride::Supported => return true,
        CaptureExclusionOverride::Unsupported => return false,
        CaptureExclusionOverride::Unset => {}
    }
    // The Windows and macOS rules are not ported. On the other systems, this
    // is false.
    false
}

/// Overrides the result of `is_capture_exclusion_supported()` until the value
/// is dropped. `ScopedClosureRunner` in C++ restores the previous value.
#[must_use]
pub struct CaptureExclusionSupportedOverride {
    previous: CaptureExclusionOverride,
}

impl Drop for CaptureExclusionSupportedOverride {
    fn drop(&mut self) {
        CAPTURE_EXCLUSION_OVERRIDE.with(|c| c.set(self.previous));
    }
}

/// `HostWindow::SetCaptureExclusionSupportedForTesting`.
pub fn set_capture_exclusion_supported_for_testing(
    supported: bool,
) -> CaptureExclusionSupportedOverride {
    let next = if supported {
        CaptureExclusionOverride::Supported
    } else {
        CaptureExclusionOverride::Unsupported
    };
    let previous = CAPTURE_EXCLUSION_OVERRIDE.with(|c| c.replace(next));
    CaptureExclusionSupportedOverride { previous }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_exclusion_override_takes_precedence() {
        {
            let _supported = set_capture_exclusion_supported_for_testing(true);
            assert!(is_capture_exclusion_supported());
        }
        {
            let _unsupported = set_capture_exclusion_supported_for_testing(false);
            assert!(!is_capture_exclusion_supported());
        }
    }

    #[test]
    fn capture_exclusion_unsupported_on_this_platform() {
        assert!(!is_capture_exclusion_supported());
    }
}
