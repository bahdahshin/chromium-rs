// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_reloader.h` and `net/dns/dns_reloader.cc`.
//!
//! The C++ code reloads the libc resolver state of a thread when the system
//! DNS configuration changes. It calls `res_ninit` and `res_nclose` on the
//! thread's `_res` structure. Those are C library calls, and this crate uses
//! safe Rust with std only, so the calls are the [`ResolverLibrary`] trait. The
//! caller supplies it: an implementation that calls the C library, or a no-op
//! where the C++ does not reload (Windows, macOS, Android and Fuchsia).
//!
//! The generation counter is shared between threads, as the C++ `lock_` and
//! `resolver_generation_` are. Each thread keeps its own [`ReloadState`], and
//! `res_nclose` runs when that thread's state is dropped.
//!
//! The C++ singleton is a `LeakyLazyInstance`. Here the shared state is an
//! [`Arc`] in a [`OnceLock`]. Each thread registers its own observer with
//! [`NetworkChangeNotifier`], which only that thread's observer list sees.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use net_base_s5::network_change_notifier::{DNSObserver, NetworkChangeNotifier};

/// The `res_ninit` and `res_nclose` calls on the resolver state of the current
/// thread.
pub trait ResolverLibrary {
    /// `res_ninit(&_res)`: loads the configuration into the thread's state.
    fn res_ninit(&self);

    /// `res_nclose(&_res)`: frees the thread's state.
    fn res_nclose(&self);
}

/// The per-thread state of `DnsReloader::ReloadState`.
struct ReloadState {
    resolver_generation: i32,
    resolver: Rc<dyn ResolverLibrary>,
}

impl Drop for ReloadState {
    /// `DnsReloader::ReloadState::~ReloadState`.
    fn drop(&mut self) {
        self.resolver.res_nclose();
    }
}

thread_local! {
    /// The C++ `tls_reload_state_`.
    static TLS_RELOAD_STATE: RefCell<Option<ReloadState>> = const { RefCell::new(None) };

    /// Keeps this thread's observer registered with the notifier.
    static REGISTERED_OBSERVER: RefCell<Option<Rc<dyn DNSObserver>>> = const { RefCell::new(None) };
}

/// The state that all threads share: `DnsReloader::resolver_generation_`,
/// protected by `DnsReloader::lock_`.
#[derive(Debug, Default)]
pub struct DnsReloader {
    resolver_generation: Mutex<i32>,
}

impl DnsReloader {
    /// `DnsReloader::MaybeReload`. Runs on any thread. If this thread has no
    /// state yet, the state is created and `res_ninit` runs. If the generation
    /// has changed since this thread last reloaded, `res_nclose` and then
    /// `res_ninit` run again.
    pub fn maybe_reload(&self, resolver: &Rc<dyn ResolverLibrary>) {
        // A poisoned lock still holds a valid counter, so it is used as it is.
        let generation = self
            .resolver_generation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let current = *generation;
        TLS_RELOAD_STATE.with_borrow_mut(|state| match state {
            None => {
                resolver.res_ninit();
                *state = Some(ReloadState {
                    resolver_generation: current,
                    resolver: Rc::clone(resolver),
                });
            }
            Some(reload_state) if reload_state.resolver_generation != current => {
                reload_state.resolver_generation = current;
                // The state is already initialized, so it can be closed first.
                reload_state.resolver.res_nclose();
                reload_state.resolver.res_ninit();
            }
            Some(_) => {}
        });
    }

    /// `DnsReloader::OnDNSChanged`: increments the generation, so every thread
    /// reloads on its next `maybe_reload`.
    fn bump_generation(&self) {
        let mut generation = self
            .resolver_generation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *generation = generation.wrapping_add(1);
    }
}

/// Adapter that lets the shared reloader be an observer of the notifier.
struct DnsObserverHandle(Arc<DnsReloader>);

impl DNSObserver for DnsObserverHandle {
    /// `DnsReloader::OnDNSChanged`.
    fn on_dns_changed(&self) {
        self.0.bump_generation();
    }
}

fn shared_reloader() -> &'static Arc<DnsReloader> {
    static DNS_RELOADER: OnceLock<Arc<DnsReloader>> = OnceLock::new();
    DNS_RELOADER.get_or_init(|| Arc::new(DnsReloader::default()))
}

/// `EnsureDnsReloaderInit`: creates the shared reloader, and registers this
/// thread's observer with the network change notifier. The C++ `DnsReloader`
/// constructor does the registration once. Here each thread that calls this
/// registers its own observer, once.
pub fn ensure_dns_reloader_init() {
    let reloader = shared_reloader();
    REGISTERED_OBSERVER.with_borrow_mut(|registered| {
        if registered.is_none() {
            let observer: Rc<dyn DNSObserver> = Rc::new(DnsObserverHandle(Arc::clone(reloader)));
            NetworkChangeNotifier::add_dns_observer(&observer);
            *registered = Some(observer);
        }
    });
}

/// `DnsReloaderMaybeReload`. It can be called from any DNS worker thread.
/// `resolver` is the resolver of the platform. A no-op resolver is correct
/// where the C++ does not reload.
pub fn dns_reloader_maybe_reload(resolver: &Rc<dyn ResolverLibrary>) {
    shared_reloader().maybe_reload(resolver);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Counts the calls, on the thread that makes them.
    #[derive(Default)]
    struct CountingResolver {
        ninit: Cell<u32>,
        nclose: Cell<u32>,
    }

    impl ResolverLibrary for CountingResolver {
        fn res_ninit(&self) {
            self.ninit.set(self.ninit.get() + 1);
        }
        fn res_nclose(&self) {
            self.nclose.set(self.nclose.get() + 1);
        }
    }

    #[test]
    fn first_call_initializes_and_later_calls_do_nothing_without_change() {
        let reloader = DnsReloader::default();
        let counting = Rc::new(CountingResolver::default());
        let resolver: Rc<dyn ResolverLibrary> = counting.clone();
        // Each test runs on its own thread, so the thread state starts empty.
        reloader.maybe_reload(&resolver);
        assert_eq!(counting.ninit.get(), 1);
        assert_eq!(counting.nclose.get(), 0);
        reloader.maybe_reload(&resolver);
        assert_eq!(counting.ninit.get(), 1);
        assert_eq!(counting.nclose.get(), 0);
    }

    #[test]
    fn a_changed_generation_closes_and_reinitializes() {
        let reloader = DnsReloader::default();
        let counting = Rc::new(CountingResolver::default());
        let resolver: Rc<dyn ResolverLibrary> = counting.clone();
        reloader.maybe_reload(&resolver);
        reloader.bump_generation();
        reloader.maybe_reload(&resolver);
        assert_eq!(counting.ninit.get(), 2);
        assert_eq!(counting.nclose.get(), 1);
        reloader.maybe_reload(&resolver);
        assert_eq!(counting.ninit.get(), 2);
        assert_eq!(counting.nclose.get(), 1);
    }

    #[test]
    fn dropping_the_thread_state_closes_the_resolver() {
        let reloader = DnsReloader::default();
        let counting = Rc::new(CountingResolver::default());
        let resolver: Rc<dyn ResolverLibrary> = counting.clone();
        reloader.maybe_reload(&resolver);
        TLS_RELOAD_STATE.with_borrow_mut(|state| state.take());
        assert_eq!(counting.nclose.get(), 1);
    }

    #[test]
    fn on_dns_changed_bumps_the_generation() {
        let reloader = Arc::new(DnsReloader::default());
        let handle = DnsObserverHandle(Arc::clone(&reloader));
        handle.on_dns_changed();
        handle.on_dns_changed();
        assert_eq!(
            *reloader
                .resolver_generation
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
            2
        );
    }
}
