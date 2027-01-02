// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gwp_asan/client/lightweight_detector/shared_state.h`.
//!
//! The C++ keeps one object of each type `T` in a static buffer, without
//! thread safety. Here the object of each type is kept in a global registry
//! behind a mutex, and `get` returns a shared handle (`Arc`) to it. Mutation
//! needs interior mutability in `T`, where the C++ writes through the pointer.
//!
//! The C++ `Get()` returns a pointer even before `Init()`, after a DCHECK. Here
//! `get` returns `None` in that case.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

type Registry = Mutex<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>;

fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `SharedState<T>`: the single shared object of type `T`.
pub struct SharedState<T>(PhantomData<T>);

impl<T: Send + Sync + 'static> SharedState<T> {
    /// `SharedState::Init(args...)`: creates the object. The C++ constructs it
    /// in place from `args`. Here the caller builds the value.
    ///
    /// The C++ DCHECKs that the object is not there yet. Here an existing
    /// object is replaced in release builds.
    pub fn init(value: T) {
        let mut map = registry().lock().unwrap_or_else(PoisonError::into_inner);
        let previous = map.insert(TypeId::of::<T>(), Arc::new(value));
        debug_assert!(previous.is_none(), "SharedState initialized twice");
    }

    /// `SharedState::Get()`: the object, if `init` was called and it was not
    /// reset.
    pub fn get() -> Option<Arc<T>> {
        let map = registry().lock().unwrap_or_else(PoisonError::into_inner);
        let shared = map.get(&TypeId::of::<T>())?.clone();
        // The registry only stores values of type `T` under the type id of `T`.
        shared.downcast::<T>().ok()
    }

    /// `SharedState::ResetForTesting()`: removes the object from the registry,
    /// if there is one. The object itself is dropped when the last handle from
    /// `get` is dropped.
    pub fn reset_for_testing() {
        let mut map = registry().lock().unwrap_or_else(PoisonError::into_inner);
        map.remove(&TypeId::of::<T>());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[derive(Debug)]
    struct Counter {
        value: AtomicU32,
    }

    #[test]
    fn init_get_and_reset() {
        // Each test uses its own type, so that the tests run in parallel.
        #[derive(Debug)]
        struct Local(u32);

        assert!(SharedState::<Local>::get().is_none());
        SharedState::<Local>::init(Local(7));
        let first = SharedState::<Local>::get();
        assert_eq!(first.as_ref().map(|s| s.0), Some(7));
        SharedState::<Local>::reset_for_testing();
        assert!(SharedState::<Local>::get().is_none());
        // Resetting again does nothing.
        SharedState::<Local>::reset_for_testing();
    }

    #[test]
    fn get_returns_the_same_object() {
        SharedState::<Counter>::init(Counter {
            value: AtomicU32::new(0),
        });
        if let Some(counter) = SharedState::<Counter>::get() {
            counter.value.fetch_add(3, Ordering::Relaxed);
        }
        let again = SharedState::<Counter>::get();
        assert_eq!(again.map(|c| c.value.load(Ordering::Relaxed)), Some(3));
        SharedState::<Counter>::reset_for_testing();
    }
}
