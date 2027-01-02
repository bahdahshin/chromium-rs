// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/unowned_inner_web_contents_client.h` and
//! `.cc`.

/// `content::UnownedInnerWebContentsClient::PassKey`.
///
/// The field is private to this module, so only this module builds a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PassKey(());

/// `content::UnownedInnerWebContentsClient`: a class with only static members,
/// which hands out the pass key that restricts who may make an unowned inner
/// web contents.
pub struct UnownedInnerWebContentsClient;

impl UnownedInnerWebContentsClient {
    /// `GetPassKeyForTesting()`.
    pub fn get_pass_key_for_testing() -> PassKey {
        Self::get_pass_key()
    }

    /// `GetPassKey()`. The C++ grants it only to `guest_contents::GuestContentsHandle`
    /// through `friend`. Rust has no friend, so this function is private here,
    /// and the other crate cannot call it.
    fn get_pass_key() -> PassKey {
        PassKey(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pass_key_for_testing_is_the_pass_key() {
        assert_eq!(
            UnownedInnerWebContentsClient::get_pass_key_for_testing(),
            UnownedInnerWebContentsClient::get_pass_key()
        );
    }
}
