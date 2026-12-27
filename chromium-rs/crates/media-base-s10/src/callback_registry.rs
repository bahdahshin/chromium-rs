// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/callback_registry.h`: a list of callbacks that are
//! run, each on the thread that registered it, when the registry is notified.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use chromium_base::task::RemotePoster;

/// `CallbackRegistration`: holds a callback in its registry while it lives.
/// Dropping it unregisters the callback.
pub trait CallbackRegistration: Send {}

/// The callback type of a registry: it is run on the thread of the poster
/// that was given to `register()`.
type Callback<A> = Arc<dyn Fn(A) + Send + Sync>;

struct Inner<A> {
    next_registration_id: u32,
    callbacks: BTreeMap<u32, (RemotePoster, Callback<A>)>,
}

/// `CallbackRegistry<void(Args...)>`. The arguments are one value of type `A`,
/// a tuple for several (`()` for none). Each callback gets its own copy of
/// the arguments: C++ forwards them into a posted task, which copies or moves
/// them. The callbacks are posted, never run inside `notify()`.
pub struct CallbackRegistry<A> {
    inner: Arc<Mutex<Inner<A>>>,
}

/// `ClosureRegistry`: a registry of callbacks with no arguments.
pub type ClosureRegistry = CallbackRegistry<()>;

impl<A> Clone for CallbackRegistry<A> {
    /// Gives another handle to the same registry. The C++ registry cannot be
    /// copied. Here a callback that registers more callbacks needs a handle to
    /// its registry, so the handles share the registry.
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<A: Clone + Send + 'static> Default for CallbackRegistry<A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A: Clone + Send + 'static> CallbackRegistry<A> {
    /// `CallbackRegistry()`.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                next_registration_id: 0,
                callbacks: BTreeMap::new(),
            })),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner<A>> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `CallbackRegistry::Register`: adds `cb`. The callback is run by a task
    /// that `poster` posts, so it runs on the thread of that poster's queue.
    /// The returned registration must be kept: dropping it unregisters `cb`.
    #[must_use]
    pub fn register(
        &self,
        poster: RemotePoster,
        cb: impl Fn(A) + Send + Sync + 'static,
    ) -> Box<dyn CallbackRegistration> {
        let mut inner = self.lock();
        // The C++ id is a uint32_t, which wraps around.
        inner.next_registration_id = inner.next_registration_id.wrapping_add(1);
        let registration_id = inner.next_registration_id;
        inner
            .callbacks
            .insert(registration_id, (poster, Arc::new(cb)));
        Box::new(RegistrationImpl {
            registry: Arc::downgrade(&self.inner),
            registration_id,
        })
    }

    /// `CallbackRegistry::Notify`: posts every registered callback with a copy
    /// of `args`. A callback whose queue is gone is dropped.
    pub fn notify(&self, args: A) {
        let inner = self.lock();
        for (poster, cb) in inner.callbacks.values() {
            let cb = Arc::clone(cb);
            let args = args.clone();
            let _posted = poster.post(move || cb(args));
        }
    }
}

struct RegistrationImpl<A> {
    registry: Weak<Mutex<Inner<A>>>,
    registration_id: u32,
}

impl<A: Send + 'static> CallbackRegistration for RegistrationImpl<A> {}

impl<A> Drop for RegistrationImpl<A> {
    fn drop(&mut self) {
        // The registry may be gone already. Then there is nothing to remove.
        let Some(inner) = self.registry.upgrade() else {
            return;
        };
        let mut inner = inner.lock().unwrap_or_else(PoisonError::into_inner);
        let removed = inner.callbacks.remove(&self.registration_id).is_some();
        debug_assert!(removed, "callback was not registered");
    }
}

#[cfg(test)]
#[path = "callback_registry_tests.rs"]
mod tests;
