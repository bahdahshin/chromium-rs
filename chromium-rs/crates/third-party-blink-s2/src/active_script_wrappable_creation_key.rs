// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/bindings/core/v8/active_script_wrappable_creation_key.h`.
//!
//! In C++ the constructor is private, and only the listed friend classes
//! (AbortSignal, Animation, ...) can create the key. Rust has no friend
//! declarations. The key has a private field, so code outside this crate can
//! only make one with `Default`. The list of friends is not ported, since it
//! names classes of other slices.

/// `blink::ActiveScriptWrappableCreationKey`: a token that shows the caller may
/// create an object that keeps itself alive while script can reach it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActiveScriptWrappableCreationKey(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_equal() {
        assert_eq!(
            ActiveScriptWrappableCreationKey::default(),
            ActiveScriptWrappableCreationKey(())
        );
    }
}
