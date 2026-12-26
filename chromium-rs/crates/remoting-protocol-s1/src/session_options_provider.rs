// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/session_options_provider.h`.

use remoting_base_s2::session_options::SessionOptions;

/// Gives the session options of the current session.
pub trait SessionOptionsProvider {
    /// Returns session options for the current session.
    fn session_options(&self) -> &SessionOptions;
}
