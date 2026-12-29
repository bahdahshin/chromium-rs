// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Small stand-ins for types of Chromium's `base` that `chromium-base` does
//! not have, and that the headers of this slice use.
//!
//! - `base::ScopedClosureRunner` is [`ScopedClosureRunner`]: it runs its closure
//!   once, when it is dropped or released.
//! - `base::CallbackListSubscription` is [`CallbackListSubscription`]: dropping
//!   it removes the callback from its list.
//! - `base::PassKey<T>` is [`PassKey`]. In C++ only the friend class can make
//!   one. In Rust the type is a plain marker, and nothing stops other code from
//!   building it.

use std::marker::PhantomData;

/// `base::ScopedClosureRunner`: runs the closure once, when this value is
/// dropped or released, and does nothing after that.
pub struct ScopedClosureRunner {
    closure: Option<Box<dyn FnOnce()>>,
}

impl ScopedClosureRunner {
    /// A runner that runs `closure` when it is dropped.
    pub fn new(closure: Box<dyn FnOnce()>) -> Self {
        Self {
            closure: Some(closure),
        }
    }

    /// A runner that runs nothing: `ScopedClosureRunner()` in C++.
    pub fn empty() -> Self {
        Self { closure: None }
    }

    /// `ScopedClosureRunner::RunAndReset()`: runs the closure now, if it has
    /// not run yet.
    pub fn run_and_reset(&mut self) {
        if let Some(closure) = self.closure.take() {
            closure();
        }
    }

    /// `ScopedClosureRunner::Release()`: gives the closure back without
    /// running it.
    pub fn release(&mut self) -> Option<Box<dyn FnOnce()>> {
        self.closure.take()
    }

    /// Whether the closure is still set.
    pub fn is_set(&self) -> bool {
        self.closure.is_some()
    }
}

impl Drop for ScopedClosureRunner {
    fn drop(&mut self) {
        self.run_and_reset();
    }
}

impl std::fmt::Debug for ScopedClosureRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScopedClosureRunner")
            .field("is_set", &self.is_set())
            .finish()
    }
}

/// `base::CallbackListSubscription`: while it lives, its callback stays in
/// the list. Dropping it runs `on_drop`, which removes the callback.
pub struct CallbackListSubscription {
    on_drop: Option<Box<dyn FnOnce()>>,
}

impl CallbackListSubscription {
    /// A subscription that runs `on_drop` when it is dropped.
    pub fn new(on_drop: Box<dyn FnOnce()>) -> Self {
        Self {
            on_drop: Some(on_drop),
        }
    }

    /// A subscription that does nothing when dropped.
    pub fn empty() -> Self {
        Self { on_drop: None }
    }
}

impl Drop for CallbackListSubscription {
    fn drop(&mut self) {
        if let Some(on_drop) = self.on_drop.take() {
            on_drop();
        }
    }
}

impl std::fmt::Debug for CallbackListSubscription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CallbackListSubscription")
            .field("is_set", &self.on_drop.is_some())
            .finish()
    }
}

/// `base::PassKey<T>`: a token that proves the caller is `T`.
pub struct PassKey<T: ?Sized>(PhantomData<fn(&T)>);

impl<T: ?Sized> PassKey<T> {
    /// Makes the token.
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}

impl<T: ?Sized> Default for PassKey<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: ?Sized> Clone for PassKey<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> Copy for PassKey<T> {}

impl<T: ?Sized> std::fmt::Debug for PassKey<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PassKey")
    }
}

/// The identity of one observer in the list of an observed object. The C++
/// list compares observers by address. Here each observer base takes a new
/// number when it is made, and the list compares the numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObserverId(u64);

impl ObserverId {
    /// A number that no other observer base has.
    pub fn next() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    /// The number.
    pub fn get(self) -> u64 {
        self.0
    }
}
