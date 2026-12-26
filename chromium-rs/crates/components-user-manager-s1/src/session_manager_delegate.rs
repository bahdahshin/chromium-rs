// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/session_manager/core/session_manager_delegate.h`: the delegate
//! through which `SessionManager` asks the higher layer to act.

/// Delegate for `SessionManager` to request actions from a higher layer. It
/// keeps the session manager separate from the browser.
pub trait SessionManagerDelegate {
    /// Requests to sign out the user from the current session. This may shut
    /// down the process and restart it to complete the sign-out.
    fn request_sign_out(&self);

    /// Requests to restart the browser.
    fn request_restart(&self);
}
