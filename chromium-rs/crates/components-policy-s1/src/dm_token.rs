// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A device management token with its status.
//!
//! Ports `components/policy/core/common/cloud/dm_token.h` and `.cc`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Valid,
    Invalid,
    Empty,
}

/// A DM token with a status, which can be:
/// - Valid: a token to make requests with. Its value cannot be empty.
/// - Invalid: the token explicitly marks this browser as unenrolled. The browser
///   should not sync policies or try to get a new DM token.
/// - Empty: the token is empty. The browser will try to get a valid token if an
///   enrollment token is present.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DMToken {
    status: Status,
    value: String,
}

impl DMToken {
    pub fn create_valid_token(value: &str) -> Self {
        Self::new(Status::Valid, value)
    }

    pub fn create_invalid_token() -> Self {
        Self::new(Status::Invalid, "")
    }

    pub fn create_empty_token() -> Self {
        Self::new(Status::Empty, "")
    }

    fn new(status: Status, value: &str) -> Self {
        Self {
            status,
            value: value.to_owned(),
        }
    }

    /// The DM token value. Only valid on a valid token.
    pub fn value(&self) -> &str {
        debug_assert!(self.is_valid());
        &self.value
    }

    pub fn is_valid(&self) -> bool {
        self.status == Status::Valid
    }

    pub fn is_invalid(&self) -> bool {
        self.status == Status::Invalid
    }

    pub fn is_empty(&self) -> bool {
        self.status == Status::Empty
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty() {
        let token = DMToken::create_empty_token();
        assert!(token.is_empty());
        assert!(!token.is_invalid());
        assert!(!token.is_valid());
    }

    #[test]
    fn invalid() {
        let token = DMToken::create_invalid_token();
        assert!(!token.is_empty());
        assert!(token.is_invalid());
        assert!(!token.is_valid());
    }

    #[test]
    fn valid() {
        let value = "whatever";
        let token = DMToken::create_valid_token(value);
        assert!(!token.is_empty());
        assert!(!token.is_invalid());
        assert!(token.is_valid());
        assert_eq!(token.value(), value);
    }
}
