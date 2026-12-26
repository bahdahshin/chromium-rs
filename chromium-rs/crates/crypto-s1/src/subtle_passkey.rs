// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A token that limits the key derivation functions to the callers that the
//! C++ code lists. Their friends are in other crates.

/// `crypto::SubtlePassKey`. Holding one is the permission to call the subtle key
/// derivation functions.
#[derive(Debug)]
pub struct SubtlePassKey(());

impl SubtlePassKey {
    /// Creates the token. Only the callers that the C++ code names as friends
    /// should call this.
    pub fn new() -> Self {
        Self(())
    }

    /// Creates a token for tests.
    pub fn for_testing() -> Self {
        Self(())
    }
}

impl Default for SubtlePassKey {
    fn default() -> Self {
        Self::new()
    }
}
