// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tells the remote WebAuthn side that its state may have changed. Ports
//! `remoting/host/webauthn/remote_webauthn_state_change_notifier.h`.

/// `RemoteWebAuthnStateChangeNotifier`.
pub trait RemoteWebAuthnStateChangeNotifier {
    /// Notifies that the remote WebAuthn state may have changed. It is safe to
    /// call this when the state has not changed.
    fn notify_state_change(&mut self);
}
