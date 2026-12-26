// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/observer_wrapper.h`.
//!
//! The C++ `operator->`, `operator*` and `get()` give the calling code a
//! pointer to the observer. A bound `mojo::Remote` has no such pointer in Rust:
//! its calls are posted with [`Remote::call`]. So the wrapper's calls are
//! [`ObserverWrapper::call`], which posts the call when a remote is bound, and
//! runs it at once on the fallback. `get()` is not ported, for that reason.
//!
//! The C++ fallback is a raw pointer that the owner keeps alive. Here it is an
//! `Rc`, which keeps the observer alive as long as the wrapper holds it.

use std::rc::Rc;

use chromium_mojom::bindings::{PendingRemote, Remote};

/// What the C++ `ptr_` points to.
enum Target<T: ?Sized + 'static> {
    /// `nullptr`: there is no observer.
    None,
    /// The bound remote.
    Remote,
    /// The fallback observer, which is used because no remote is bound.
    Fallback(Rc<T>),
}

/// `network::ObserverWrapper`: an observer that is either a Mojo remote or,
/// if none is bound, a local fallback.
pub struct ObserverWrapper<T: ?Sized + 'static> {
    /// `remote_`: the Mojo connection, if one was provided.
    remote: Option<Remote<T>>,
    /// `ptr_`.
    target: Target<T>,
}

impl<T: ?Sized + 'static> Default for ObserverWrapper<T> {
    /// The default constructor initializes with no observer.
    fn default() -> Self {
        Self {
            remote: None,
            target: Target::None,
        }
    }
}

impl<T: ?Sized + 'static> ObserverWrapper<T> {
    /// `ObserverWrapper(PendingRemote<T> remote, T* fallback = nullptr)`. If
    /// the remote is valid it is bound, and the wrapper uses it. Otherwise the
    /// wrapper uses the fallback.
    pub fn new(remote: Option<PendingRemote<T>>, fallback: Option<Rc<T>>) -> Self {
        match remote {
            Some(remote) => Self {
                remote: Some(remote.bind()),
                target: Target::Remote,
            },
            None => Self {
                remote: None,
                target: fallback.map_or(Target::None, Target::Fallback),
            },
        }
    }

    /// `explicit operator bool`: whether the wrapper has an observer.
    pub fn is_some(&self) -> bool {
        !matches!(self.target, Target::None)
    }

    /// The calls of `operator->` and `operator*`. A bound remote posts the call,
    /// and the fallback runs it at once.
    ///
    /// # Panics
    ///
    /// Panics if there is no observer, as the C++ `CHECK(get())` does.
    pub fn call(&self, call: impl FnOnce(&T) + 'static) {
        match (&self.target, &self.remote) {
            (Target::Remote, Some(remote)) => remote.call(call),
            (Target::Fallback(observer), _) => call(observer.as_ref()),
            _ => panic!("ObserverWrapper has no observer"),
        }
    }

    /// `TakeRemote`: takes the Mojo connection. The wrapper then has no
    /// observer, even if it had a fallback. Returns `None` if no remote was
    /// bound.
    pub fn take_remote(&mut self) -> Option<Remote<T>> {
        self.target = Target::None;
        self.remote.take()
    }
}
