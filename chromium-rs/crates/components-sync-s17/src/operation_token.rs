// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `feed::OperationToken` and `feed::OperationToken::Operation`, from
//! `components/feed/core/v2/operation_token.h` and `.cc`.
//!
//! An `Operation` hands out tokens. A token is alive while its operation is
//! alive and has not been reset. `Operation::reset` makes all existing tokens
//! report that the operation is gone, and later tokens are alive again.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `feed::OperationToken`: a weak handle to an `Operation`.
#[derive(Clone, Debug, Default)]
pub struct OperationToken {
    // The generation of the operation that this token belongs to. The
    // operation holds the only strong reference to it.
    token: Weak<()>,
}

impl OperationToken {
    /// `OperationToken::MakeInvalid()`: a token that is never alive.
    pub fn make_invalid() -> Self {
        Self::default()
    }

    /// `explicit operator bool()`: whether the operation is alive.
    pub fn is_alive(&self) -> bool {
        self.token.strong_count() > 0
    }
}

/// `feed::OperationToken::Operation`: an operation that can be tracked by
/// tokens.
#[derive(Debug)]
pub struct Operation {
    // Dropping this, or resetting it, makes every token of this generation
    // report that the operation is gone.
    generation: RefCell<Rc<()>>,
}

impl Default for Operation {
    fn default() -> Self {
        Self {
            generation: RefCell::new(Rc::new(())),
        }
    }
}

impl Operation {
    /// `OperationToken::Operation::Reset()`: all existing tokens become
    /// invalid, and this operation starts a new generation.
    pub fn reset(&self) {
        *self.generation.borrow_mut() = Rc::new(());
    }

    /// `OperationToken::Operation::Token()`: a token for this operation.
    pub fn token(&self) -> OperationToken {
        OperationToken {
            token: Rc::downgrade(&self.generation.borrow()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_initially_valid() {
        let op = Operation::default();
        assert!(op.token().is_alive());
    }

    #[test]
    fn not_valid_after_destructor() {
        let token = {
            let op = Operation::default();
            let token = op.token();
            assert!(token.is_alive());
            token
        };
        assert!(!token.is_alive());
    }

    #[test]
    fn not_valid_after_reset() {
        let op = Operation::default();
        let token = op.token();
        op.reset();
        assert!(!token.is_alive());
    }

    #[test]
    fn new_tokens_after_reset() {
        let op = Operation::default();
        let first = op.token();
        op.reset();
        assert!(!first.is_alive());
        let token = op.token();
        assert!(token.is_alive());
    }

    #[test]
    fn make_invalid() {
        assert!(!OperationToken::make_invalid().is_alive());
    }
}
