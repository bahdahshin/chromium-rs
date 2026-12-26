// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sql/internal_api_token.h`.
//!
//! In C++ the constructor is private, and only the classes and functions that
//! are friends of `InternalApiToken` can make one. Rust has no friend classes, so
//! the constructor here is public. The rule that only those callers create a
//! token is kept by the callers, as in the C++ comments.
//!
//! The declarations in `sql::test` (`ColumnInfo`, `CorruptSizeInHeader` and
//! `GetUncheckpointedFrameCount`) are friends of the token. They are defined by
//! other files of `sql/`, so they are not here.

/// `sql::InternalApiToken`: a value that proves the caller may use the internal
/// `sql` API.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InternalApiToken {
    _private: (),
}

impl InternalApiToken {
    /// `InternalApiToken()`: the token. Only the `sql` internals should call this.
    pub fn new() -> Self {
        Self { _private: () }
    }
}

impl Default for InternalApiToken {
    /// The same token as [`InternalApiToken::new`].
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_equal() {
        assert_eq!(InternalApiToken::new(), InternalApiToken::default());
    }
}
