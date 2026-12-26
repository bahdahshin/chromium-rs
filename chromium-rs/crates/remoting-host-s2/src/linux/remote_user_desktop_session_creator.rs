// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/remote_user_desktop_session_creator.h`.

use remoting_base_s1::loggable::Loggable;

/// `RemoteUserDesktopSessionCreator::Callback`.
pub type Callback = Box<dyn FnOnce(Result<(), Loggable>)>;

/// Requests a graphical session for a local user, so that a remote client can
/// connect to it.
pub trait RemoteUserDesktopSessionCreator {
    /// Requests a graphical session for `username`, which must be the canonical
    /// passwd name. `callback` runs with success if the request was accepted,
    /// or with an error otherwise. It may run after the caller stopped waiting,
    /// or it may be dropped without running if `self` is destroyed first.
    fn create_session(&mut self, username: &str, callback: Callback);
}
