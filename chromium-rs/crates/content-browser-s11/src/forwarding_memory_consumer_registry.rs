// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/memory_coordinator/forwarding_memory_consumer_registry.{h,cc}`.
//!
//! A [`ForwardingMemoryConsumerRegistry`] lives on one thread and forwards
//! each consumer that registers with it to the registry of the main thread.
//! The C++ does that with `base::AsyncMemoryConsumerRegistration`, which posts
//! the registration to the main thread and posts the notifications back. Here
//! the two threads are reached through [`RemotePoster`]s of `chromium_base`,
//! and the registry of the main thread is the trait
//! [`MainMemoryConsumerRegistry`].
//!
//! The consumers of one thread are kept in a thread-local table, as the C++
//! consumers live on one sequence. A notification that arrives after its
//! consumer has gone finds nothing in that table, as the C++ `WeakPtr` of the
//! registration would be invalid.

use cc_base_s3::memory_coordinator::{MemoryConsumerTraits, MemoryLimit};
use chromium_base::task::RemotePoster;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[cfg(test)]
mod tests;

/// A consumer on the thread of the forwarding registry: the `base::MemoryConsumer`
/// that the notifications are delivered to.
pub trait ForwardedConsumer {
    /// `IsPassive()`.
    fn is_passive(&self) -> bool;
    /// `UpdateMemoryLimit(limit)`: the consumer stores `limit` and then runs
    /// its `OnUpdateMemoryLimit`.
    fn update_memory_limit(&self, limit: MemoryLimit);
    /// `ReleaseMemory()`: runs `OnReleaseMemory`.
    fn release_memory(&self);
}

/// The registry of the main thread, as the forwarding registries use it. Its
/// calls run on the main thread, which the [`RemotePoster`]s of the forwarding
/// registries post to. It is `Send + Sync`, since it is shared with them.
pub trait MainMemoryConsumerRegistry: Send + Sync {
    /// `MemoryConsumerRegistry::memory_limit()`: the limit of the main thread.
    fn memory_limit(&self) -> MemoryLimit;
    /// Registers the forwarded consumer `key`. The registry notifies
    /// `consumer` on the main thread.
    fn register(
        &self,
        key: u64,
        name: &str,
        traits: MemoryConsumerTraits,
        consumer: Arc<dyn MainThreadConsumer>,
    );
    /// Removes the consumer that `register` registered under `key`.
    fn unregister(&self, key: u64);
}

/// The consumer that the main registry sees for a forwarded consumer: the
/// `AsyncMemoryConsumerRegistration::MainThread` of the C++.
pub trait MainThreadConsumer: Send + Sync {
    /// `IsPassive()` of the forwarded consumer.
    fn is_passive(&self) -> bool;
    /// `OnUpdateMemoryLimit()`: the main registry changed its limit to `limit`.
    fn on_update_memory_limit(&self, limit: MemoryLimit);
    /// `OnReleaseMemory()`: the main registry asks for memory.
    fn on_release_memory(&self);
}

/// Whether a registration checks, when it is destroyed, that its registry is
/// still alive (`base::MemoryConsumerRegistration::CheckUnregister`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckUnregister {
    Enabled,
    Disabled,
}

/// The next key of a forwarded consumer. Keys are unique in the process, so
/// that the thread-local table of one thread never mixes two registries.
static NEXT_KEY: AtomicU64 = AtomicU64::new(1);

thread_local! {
    /// The consumers forwarded from the threads, by key. Entries are weak, so
    /// a consumer that is destroyed is not kept alive here.
    static FORWARDED: RefCell<HashMap<u64, Weak<dyn ForwardedConsumer>>> =
        RefCell::new(HashMap::new());
}

/// The consumer registered under `key` on this thread, if it is still alive.
fn lookup(key: u64) -> Option<Rc<dyn ForwardedConsumer>> {
    FORWARDED
        .try_with(|forwarded| forwarded.borrow().get(&key).and_then(Weak::upgrade))
        .ok()
        .flatten()
}

/// `NotifyUpdateMemoryLimit` of the forwarding side.
fn deliver_update_memory_limit(key: u64, limit: MemoryLimit) {
    // The table is not borrowed while the consumer runs.
    if let Some(consumer) = lookup(key) {
        consumer.update_memory_limit(limit);
    }
}

/// `NotifyReleaseMemory` of the forwarding side.
fn deliver_release_memory(key: u64) {
    if let Some(consumer) = lookup(key) {
        consumer.release_memory();
    }
}

/// The main-thread end of one forwarded consumer. It posts the notifications
/// back to the thread of the forwarding registry.
struct MainThreadProxy {
    key: u64,
    is_passive: bool,
    forward: RemotePoster,
}

impl MainThreadConsumer for MainThreadProxy {
    fn is_passive(&self) -> bool {
        self.is_passive
    }

    fn on_update_memory_limit(&self, limit: MemoryLimit) {
        let key = self.key;
        self.forward
            .post(move || deliver_update_memory_limit(key, limit));
    }

    fn on_release_memory(&self) {
        let key = self.key;
        self.forward.post(move || deliver_release_memory(key));
    }
}

/// One forwarded registration. Dropping it removes the consumer from the
/// thread-local table and unregisters it on the main thread.
struct AsyncRegistration {
    key: u64,
    main: Arc<dyn MainMemoryConsumerRegistry>,
    main_poster: RemotePoster,
}

impl Drop for AsyncRegistration {
    fn drop(&mut self) {
        let key = self.key;
        // The removed weak pointer is dropped after the table is unborrowed.
        let _ = FORWARDED.try_with(|forwarded| forwarded.borrow_mut().remove(&key));
        let main = Arc::clone(&self.main);
        self.main_poster.post(move || main.unregister(key));
    }
}

/// The state of a registry. Consumers hold it weakly, and use it to unregister.
struct Inner {
    main: Arc<dyn MainMemoryConsumerRegistry>,
    main_poster: RemotePoster,
    forward_poster: RemotePoster,
    /// The registrations by the address of their consumer, as the C++ map is
    /// keyed by the consumer pointer. The address is never dereferenced.
    registrations: HashMap<usize, AsyncRegistration>,
    /// The registrations with [`CheckUnregister::Enabled`] that are alive.
    checked_registrations: usize,
}

impl Inner {
    /// `OnMemoryConsumerAdded`: forwards `consumer` to the main thread. The
    /// traits are passed on unchanged.
    fn on_memory_consumer_added(
        &mut self,
        name: &str,
        traits: MemoryConsumerTraits,
        consumer: &Rc<dyn ForwardedConsumer>,
    ) -> usize {
        let address = Rc::as_ptr(consumer) as *const () as usize;
        assert!(
            !self.registrations.contains_key(&address),
            "a consumer is registered once"
        );

        let key = NEXT_KEY.fetch_add(1, Ordering::Relaxed);
        let is_passive = consumer.is_passive();
        FORWARDED.with(|forwarded| {
            forwarded.borrow_mut().insert(key, Rc::downgrade(consumer));
        });

        // The registration runs on the main thread. If the main registry
        // already has a limit that is not the default, the consumer is told
        // about it, as `MainThread::Init` does.
        let proxy: Arc<dyn MainThreadConsumer> = Arc::new(MainThreadProxy {
            key,
            is_passive,
            forward: self.forward_poster.clone(),
        });
        let main = Arc::clone(&self.main);
        let name = name.to_string();
        self.main_poster.post(move || {
            let limit = main.memory_limit();
            main.register(key, &name, traits, Arc::clone(&proxy));
            if limit != MemoryLimit::default_limit() {
                proxy.on_update_memory_limit(limit);
            }
        });

        self.registrations.insert(
            address,
            AsyncRegistration {
                key,
                main: Arc::clone(&self.main),
                main_poster: self.main_poster.clone(),
            },
        );
        address
    }

    /// `OnMemoryConsumerRemoved`: drops the registration of the consumer at
    /// `address`.
    fn on_memory_consumer_removed(&mut self, address: usize) {
        let removed = self.registrations.remove(&address);
        assert!(removed.is_some(), "the consumer was registered");
        drop(removed);
    }
}

/// The registry of one thread, which forwards its consumers to the main thread.
///
/// It must be used on the thread that created it. Its destructor removes all
/// the consumers that remain, as `NotifyDestruction` does.
pub struct ForwardingMemoryConsumerRegistry {
    inner: Rc<RefCell<Inner>>,
    /// Tells whether the consumer with the given name is disabled by a feature
    /// override. A disabled consumer is neither forwarded nor notified.
    is_disabled: Box<dyn Fn(&str) -> bool>,
}

impl ForwardingMemoryConsumerRegistry {
    /// Creates a registry for the thread that calls it. `main` runs on the main
    /// thread, which `main_poster` posts to, and `forward_poster` posts to
    /// the thread of this registry. `is_disabled` gives the consumers that the
    /// feature overrides disable (the `OnFeatureListInitialized` of the C++).
    pub fn new(
        main: Arc<dyn MainMemoryConsumerRegistry>,
        main_poster: RemotePoster,
        forward_poster: RemotePoster,
        is_disabled: Box<dyn Fn(&str) -> bool>,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                main,
                main_poster,
                forward_poster,
                registrations: HashMap::new(),
                checked_registrations: 0,
            })),
            is_disabled,
        }
    }

    /// `size_for_testing()`: the number of registered consumers.
    pub fn size_for_testing(&self) -> usize {
        self.inner.borrow().registrations.len()
    }

    /// Registers `consumer` with this registry, as `base::MemoryConsumerRegistration`
    /// does. The registration removes the consumer when it is dropped. A
    /// consumer that is disabled by a feature override is not forwarded, as
    /// the C++ `AddMemoryConsumer` returns before `OnMemoryConsumerAdded`.
    pub fn register_consumer(
        &self,
        name: &str,
        traits: MemoryConsumerTraits,
        consumer: &Rc<dyn ForwardedConsumer>,
        check_unregister: CheckUnregister,
    ) -> ConsumerRegistration {
        if (self.is_disabled)(name) {
            return ConsumerRegistration {
                inner: None,
                address: 0,
                check_unregister,
            };
        }
        let address = {
            let mut inner = self.inner.borrow_mut();
            let address = inner.on_memory_consumer_added(name, traits, consumer);
            if check_unregister == CheckUnregister::Enabled {
                inner.checked_registrations += 1;
            }
            address
        };
        ConsumerRegistration {
            inner: Some(Rc::downgrade(&self.inner)),
            address,
            check_unregister,
        }
    }
}

impl Drop for ForwardingMemoryConsumerRegistry {
    fn drop(&mut self) {
        // The registrations that remain are removed. A registration that checks
        // its unregistration must not be alive now.
        let registrations = {
            let mut inner = self.inner.borrow_mut();
            assert_eq!(
                inner.checked_registrations, 0,
                "a checked consumer is unregistered before the registry"
            );
            std::mem::take(&mut inner.registrations)
        };
        drop(registrations);
        assert!(self.inner.borrow().registrations.is_empty());
    }
}

/// The registration of one consumer with a [`ForwardingMemoryConsumerRegistry`].
/// It holds no registry if the consumer is disabled by a feature override.
pub struct ConsumerRegistration {
    inner: Option<Weak<RefCell<Inner>>>,
    address: usize,
    check_unregister: CheckUnregister,
}

impl Drop for ConsumerRegistration {
    fn drop(&mut self) {
        let Some(inner) = self.inner.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let mut inner = inner.borrow_mut();
        if self.check_unregister == CheckUnregister::Enabled {
            inner.checked_registrations -= 1;
        }
        // The registration is removed here, and the consumer has no registration
        // left to remove it twice.
        if inner.registrations.contains_key(&self.address) {
            inner.on_memory_consumer_removed(self.address);
        }
    }
}
