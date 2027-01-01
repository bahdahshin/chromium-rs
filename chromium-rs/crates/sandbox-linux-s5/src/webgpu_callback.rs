// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/webgpu/callback.h`: the callbacks that the WebGPU C API gets
//! as a `void*` user data.
//!
//! In C++ a callback object is allocated, its address is given to the C API as
//! the user data, and the C trampoline calls the object back through that
//! address. A once callback deletes itself after it has run, and a repeating
//! callback lives until its owner deletes it. Raw pointers are not in safe
//! Rust, so the user data here is a [`Userdata`] token, and the objects are
//! kept in a [`WgpuCallbacks`] registry. The registry is the owner. The
//! trampoline that the C API calls is written in the crate that calls the C
//! API, and calls [`WgpuCallbacks::run_once`] or
//! [`WgpuCallbacks::run_repeating`] with the token.
//!
//! The C++ arguments of a callback are one tuple here, `A`, and the result is
//! `R`.

use std::collections::HashMap;

/// The user data that the C API gets in place of the `void*` of the C++
/// callback object. It is never zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Userdata(u64);

impl Userdata {
    /// The number of the token, which the C API side stores as its pointer.
    pub fn as_u64(self) -> u64 {
        self.0
    }
}

/// The registry of the callbacks of one WebGPU client.
///
/// `A` is the tuple of the arguments of the callback and `R` its result. The
/// registry is not shared between threads by itself.
pub struct WgpuCallbacks<A, R> {
    next_token: u64,
    once: HashMap<u64, Box<dyn FnOnce(A) -> R>>,
    repeating: HashMap<u64, Box<dyn Fn(A) -> R>>,
}

impl<A, R> Default for WgpuCallbacks<A, R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A, R> WgpuCallbacks<A, R> {
    /// An empty registry.
    pub fn new() -> Self {
        WgpuCallbacks {
            next_token: 1,
            once: HashMap::new(),
            repeating: HashMap::new(),
        }
    }

    fn next_userdata(&mut self) -> Userdata {
        let token = self.next_token;
        // Tokens are never reused, so a stale token does not reach a new
        // callback. They start at 1, so that they are not zero.
        self.next_token = self.next_token.wrapping_add(1);
        Userdata(token)
    }

    /// `MakeWGPUOnceCallback` and `BindWGPUOnceCallback`: registers a callback
    /// that runs at most once, and returns its user data.
    pub fn make_once(&mut self, callback: impl FnOnce(A) -> R + 'static) -> Userdata {
        let userdata = self.next_userdata();
        self.once.insert(userdata.0, Box::new(callback));
        userdata
    }

    /// `MakeWGPURepeatingCallback` and `BindWGPURepeatingCallback`: registers a
    /// callback that can run many times until it is released, and returns its
    /// user data.
    pub fn make_repeating(&mut self, callback: impl Fn(A) -> R + 'static) -> Userdata {
        let userdata = self.next_userdata();
        self.repeating.insert(userdata.0, Box::new(callback));
        userdata
    }

    /// `WGPUOnceCallback::CallUnboundOnceCallback`: runs the once callback with
    /// the token and removes it. The callback is taken out of the registry
    /// before it runs, so it may drop what it holds after it has run.
    ///
    /// Gives `None` when the token is not a once callback, or when it has
    /// already run. The C++ code has no such check. Here a token that has run
    /// is simply not found.
    pub fn run_once(&mut self, userdata: Userdata, args: A) -> Option<R> {
        let callback = self.once.remove(&userdata.0)?;
        Some(callback(args))
    }

    /// `WGPURepeatingCallback::CallUnboundRepeatingCallback`: runs the
    /// repeating callback with the token. Gives `None` when the token is not a
    /// repeating callback.
    pub fn run_repeating(&mut self, userdata: Userdata, args: A) -> Option<R> {
        let callback = self.repeating.get(&userdata.0)?;
        Some(callback(args))
    }

    /// Deletes a repeating callback, as the owner of the C++ object does.
    /// Returns `false` when the token is not a repeating callback. The callback
    /// is dropped after the registry has let go of it.
    pub fn release(&mut self, userdata: Userdata) -> bool {
        let removed = self.repeating.remove(&userdata.0);
        removed.is_some()
    }

    /// The number of callbacks that are still registered.
    pub fn len(&self) -> usize {
        self.once.len() + self.repeating.len()
    }

    /// Whether no callback is registered.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn once_callback_runs_once_and_is_removed() {
        let mut callbacks: WgpuCallbacks<(i32,), i32> = WgpuCallbacks::new();
        let userdata = callbacks.make_once(|(value,)| value * 2);
        assert_ne!(userdata.as_u64(), 0);
        assert_eq!(callbacks.len(), 1);
        assert_eq!(callbacks.run_once(userdata, (21,)), Some(42));
        assert!(callbacks.is_empty());
        // The second call finds nothing.
        assert_eq!(callbacks.run_once(userdata, (21,)), None);
    }

    #[test]
    fn once_callback_drops_its_captures_after_it_runs() {
        let mut callbacks: WgpuCallbacks<(), ()> = WgpuCallbacks::new();
        let held = Rc::new(Cell::new(0));
        let captured = Rc::clone(&held);
        let userdata = callbacks.make_once(move |()| captured.set(captured.get() + 1));
        // The registry holds one reference, the test holds one.
        assert_eq!(Rc::strong_count(&held), 2);
        assert_eq!(callbacks.run_once(userdata, ()), Some(()));
        assert_eq!(held.get(), 1);
        // The callback was removed after it ran, and dropped its capture.
        assert_eq!(Rc::strong_count(&held), 1);
    }

    #[test]
    fn repeating_callback_runs_many_times_until_released() {
        let mut callbacks: WgpuCallbacks<(i32,), i32> = WgpuCallbacks::new();
        let userdata = callbacks.make_repeating(|(value,)| value + 1);
        assert_eq!(callbacks.run_repeating(userdata, (1,)), Some(2));
        assert_eq!(callbacks.run_repeating(userdata, (5,)), Some(6));
        assert!(callbacks.release(userdata));
        assert_eq!(callbacks.run_repeating(userdata, (5,)), None);
        assert!(!callbacks.release(userdata));
    }

    #[test]
    fn kinds_do_not_cross() {
        let mut callbacks: WgpuCallbacks<(), ()> = WgpuCallbacks::new();
        let once = callbacks.make_once(|()| ());
        let repeating = callbacks.make_repeating(|()| ());
        assert_eq!(callbacks.run_repeating(once, ()), None);
        assert_eq!(callbacks.run_once(repeating, ()), None);
        assert!(!callbacks.release(once));
        // The once callback is still there.
        assert_eq!(callbacks.len(), 2);
        assert_eq!(callbacks.run_once(once, ()), Some(()));
    }

    #[test]
    fn tokens_are_not_reused() {
        let mut callbacks: WgpuCallbacks<(), ()> = WgpuCallbacks::new();
        let first = callbacks.make_once(|()| ());
        assert_eq!(callbacks.run_once(first, ()), Some(()));
        let second = callbacks.make_once(|()| ());
        assert_ne!(first, second);
        assert_eq!(callbacks.run_once(first, ()), None);
    }

    #[test]
    fn unknown_token_gives_nothing() {
        let mut callbacks: WgpuCallbacks<(), ()> = WgpuCallbacks::default();
        let unknown = Userdata(999);
        assert_eq!(callbacks.run_once(unknown, ()), None);
        assert_eq!(callbacks.run_repeating(unknown, ()), None);
        assert!(!callbacks.release(unknown));
    }
}
