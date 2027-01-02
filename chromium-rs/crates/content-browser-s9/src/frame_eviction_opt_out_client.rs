// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/frame_eviction_opt_out_client.h` and `.cc`.
//!
//! The C++ pass key can only be made by a few friend classes. In Rust the
//! token has a private field, so only this module builds it. The friend
//! classes are in other crates and are not named here.

/// `FrameEvictionOptOutClient::PassKey`: a token that shows the caller may opt
/// out of frame eviction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PassKey(());

/// `FrameEvictionOptOutClient`: holds only the pass key. The private field
/// keeps it from being built, as the C++ `FrameEvictionOptOutClient() = delete`.
#[derive(Debug)]
pub struct FrameEvictionOptOutClient(());

impl FrameEvictionOptOutClient {
    /// `GetPassKeyForTesting`: the pass key for tests.
    pub fn get_pass_key_for_testing() -> PassKey {
        Self::get_pass_key()
    }

    /// `GetPassKey`. Only the crate's own code calls it.
    pub(crate) fn get_pass_key() -> PassKey {
        PassKey(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pass_key_for_testing_is_the_pass_key() {
        assert_eq!(
            FrameEvictionOptOutClient::get_pass_key_for_testing(),
            FrameEvictionOptOutClient::get_pass_key()
        );
    }
}
