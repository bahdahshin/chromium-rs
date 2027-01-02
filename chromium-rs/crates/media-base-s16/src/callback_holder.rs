// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/callback_holder.h`.
//!
//! `CallbackHolder` stores one callback. It can be told to hold the callback:
//! a later `run_or_hold` then keeps the callback and the arguments it was given,
//! and `run_held_callback` runs them.
//!
//! In C++ the template parameter is `CB`, a `base::OnceCallback` or a
//! `base::OnceClosure`. Here the argument tuple is the parameter: `()` for a
//! closure, and `(A, B)` for a callback of two arguments.

/// Stores a callback, and holds it on request.
///
/// `Args` is the argument tuple of the callback. `run_or_hold` takes the
/// arguments as one tuple value.
pub struct CallbackHolder<'a, Args> {
    hold: bool,
    original_cb: Option<Box<dyn FnOnce(Args) + 'a>>,
    // The held callback, with the arguments that `run_or_hold` was given.
    held_cb: Option<Box<dyn FnOnce() + 'a>>,
}

impl<'a, Args: 'a> CallbackHolder<'a, Args> {
    /// Creates a holder with no callback, which does not hold.
    pub fn new() -> Self {
        Self {
            hold: false,
            original_cb: None,
            held_cb: None,
        }
    }

    /// Sets the callback to be potentially held.
    ///
    /// Debug builds check that no callback is stored or held.
    pub fn set_callback(&mut self, cb: impl FnOnce(Args) + 'a) {
        debug_assert!(self.original_cb.is_none());
        debug_assert!(self.held_cb.is_none());
        self.original_cb = Some(Box::new(cb));
    }

    /// Returns true when no callback is stored and none is held.
    pub fn is_null(&self) -> bool {
        self.original_cb.is_none() && self.held_cb.is_none()
    }

    /// Holds the callback when `run_or_hold` is called.
    pub fn hold_callback(&mut self) {
        self.hold = true;
    }

    /// Runs the callback with `args`, or holds it with `args` when holding was
    /// requested. The held callback is not run until `run_held_callback`.
    ///
    /// # Panics
    ///
    /// Panics when no callback is stored.
    pub fn run_or_hold(&mut self, args: Args) {
        debug_assert!(self.held_cb.is_none());
        let Some(original) = self.original_cb.take() else {
            panic!("CallbackHolder::run_or_hold called without a callback");
        };
        if self.hold {
            self.held_cb = Some(Box::new(move || original(args)));
        } else {
            original(args);
        }
    }

    /// Releases the held callback and runs it.
    ///
    /// # Panics
    ///
    /// Panics when no callback is held. Debug builds also check that holding
    /// was requested.
    pub fn run_held_callback(&mut self) {
        debug_assert!(self.hold);
        let Some(held) = self.held_cb.take() else {
            panic!("CallbackHolder::run_held_callback called without a held callback");
        };
        self.hold = false;
        held();
    }
}

impl<'a, Args: 'a> Default for CallbackHolder<'a, Args> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Args> Drop for CallbackHolder<'_, Args> {
    fn drop(&mut self) {
        debug_assert!(self.original_cb.is_none());
        debug_assert!(self.held_cb.is_none());
    }
}

#[cfg(test)]
#[path = "callback_holder_tests.rs"]
mod tests;
