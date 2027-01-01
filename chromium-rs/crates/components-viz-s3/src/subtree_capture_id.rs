// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/common/surfaces/subtree_capture_id.{h,cc}`.

use chromium_base::token::Token;
use std::fmt;

/// `viz::SubtreeCaptureId`: identifies a layer subtree that can be captured
/// on its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SubtreeCaptureId {
    subtree_id: Token,
}

impl SubtreeCaptureId {
    pub const fn new(subtree_id: Token) -> Self {
        Self { subtree_id }
    }

    /// `is_valid()`: the token is not zero.
    pub fn is_valid(&self) -> bool {
        !self.subtree_id.is_zero()
    }

    pub const fn subtree_id(&self) -> &Token {
        &self.subtree_id
    }

    /// `SubtreeCaptureId::ToString`.
    pub fn to_string_plain(&self) -> String {
        format!("SubtreeCaptureId({})", self.subtree_id)
    }
}

impl fmt::Display for SubtreeCaptureId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_plain())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_invalid() {
        assert!(!SubtreeCaptureId::default().is_valid());
    }

    #[test]
    fn non_zero_token_is_valid() {
        let id = SubtreeCaptureId::new(Token { high: 1, low: 0 });
        assert!(id.is_valid());
        assert_eq!(id.subtree_id(), &Token { high: 1, low: 0 });
    }

    #[test]
    fn to_string_wraps_the_token() {
        let id = SubtreeCaptureId::new(Token { high: 0, low: 0xAB });
        assert_eq!(
            id.to_string_plain(),
            "SubtreeCaptureId(000000000000000000000000000000AB)"
        );
    }
}
