// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/ports/port_locker.h`
//! and `port_locker.cc`.
//!
//! A [`PortLocker`] locks the ports of a sequence in the order of their
//! addresses, so that two threads that lock the same ports cannot deadlock.
//! The lock of a port is the mutex of its [`SharedPort`] (see `chromeos-ash-s4`).
//! The locker holds the guards and releases them when it is dropped.
//!
//! The C++ class is `STACK_ALLOCATED`. Rust has no such rule, so a locker can
//! be moved to the heap. It still holds guards, which are not `Send`, so it
//! stays on the thread that locked the ports.

use std::cell::Cell;
use std::sync::{Arc, MutexGuard, PoisonError};

use chromeos_ash_s4::port::{Port, SharedPort};
use chromeos_ash_s4::port_ref::PortRef;

thread_local! {
    /// The number of lockers that are alive on this thread. The C++ keeps a
    /// pointer to the innermost locker, but the only use of it is the check
    /// that no locker is alive.
    static LOCKERS_ALIVE: Cell<usize> = const { Cell::new(0) };
}

/// The address of a port's lock, which orders the locks.
fn lock_address(port: &SharedPort) -> usize {
    Arc::as_ptr(port) as usize
}

/// `PortLocker`: holds the locks of several ports at once.
///
/// The C++ allows one locker per thread, and checks it only in `DCHECK` builds.
/// This port does not check it. A second locker that takes a port which the
/// first one holds blocks on the same thread, as in the C++.
pub struct PortLocker<'a> {
    /// The lock address of each locked port, with the guard of its lock. The
    /// order is the lock order, which is also the order of release.
    locked: Vec<(usize, MutexGuard<'a, Port>)>,
}

impl<'a> PortLocker<'a> {
    /// `PortLocker(const PortRef** port_refs, size_t num_ports)`.
    ///
    /// Sorts `port_refs` by the address of their ports, as the C++ does, so the
    /// caller's sequence may be reordered. Then locks every port, and returns
    /// once all the locks are held.
    ///
    /// # Panics
    ///
    /// Panics if a port reference has no port (the C++ `CHECK`), or if the same
    /// port appears twice. The C++ would deadlock in the second case, since its
    /// lock is not recursive.
    pub fn new(port_refs: &mut [&'a PortRef]) -> Self {
        port_refs.sort_by_key(|port_ref| port_ref.port().map(lock_address));
        let shared: Vec<&'a SharedPort> = port_refs
            .iter()
            .filter_map(|&port_ref| port_ref.port())
            .collect();
        assert_eq!(
            shared.len(),
            port_refs.len(),
            "PortLocker: a port reference has no port"
        );
        let mut locked: Vec<(usize, MutexGuard<'a, Port>)> = Vec::with_capacity(shared.len());
        let mut previous_address = None;
        for port in shared {
            let address = lock_address(port);
            assert!(
                previous_address != Some(address),
                "PortLocker: the same port is locked twice"
            );
            previous_address = Some(address);
            // A poisoned lock is taken as it is: the C++ has no poisoning.
            let guard = port.lock().unwrap_or_else(PoisonError::into_inner);
            locked.push((address, guard));
        }
        LOCKERS_ALIVE.with(|count| count.set(count.get() + 1));
        Self { locked }
    }

    /// `AssertNoPortsLockedOnCurrentThread()`. The C++ check is compiled only
    /// with `DCHECK`s on. Here it is a `debug_assert`.
    pub fn assert_no_ports_locked_on_current_thread() {
        debug_assert_eq!(
            LOCKERS_ALIVE.with(Cell::get),
            0,
            "a port is locked on this thread"
        );
    }

    /// The position of the lock of `port_ref`'s port, or `None` if the port
    /// reference has no port.
    fn position_of(&self, port_ref: &PortRef) -> Option<usize> {
        let address = lock_address(port_ref.port()?);
        self.locked
            .iter()
            .position(|(locked, _)| *locked == address)
    }

    /// `GetPort(const PortRef&)`: the port of `port_ref`, which must be locked
    /// by this locker.
    ///
    /// Returns `None` if the port reference has no port. The C++ returns the
    /// port in that case too, as a null pointer. A port that is not locked by
    /// this locker is a `DCHECK` failure in the C++, and a `debug_assert` here.
    pub fn get_port(&self, port_ref: &PortRef) -> Option<&Port> {
        let position = self.position_of(port_ref);
        debug_assert!(
            port_ref.port().is_none() || position.is_some(),
            "the port is not locked by this PortLocker"
        );
        let (_, guard) = self.locked.get(position?)?;
        Some(&**guard)
    }

    /// The mutable form of [`PortLocker::get_port`]. The C++ `GetPort` is
    /// `const` but returns a mutable pointer, so Rust asks for `&mut self`.
    pub fn get_port_mut(&mut self, port_ref: &PortRef) -> Option<&mut Port> {
        let position = self.position_of(port_ref);
        debug_assert!(
            port_ref.port().is_none() || position.is_some(),
            "the port is not locked by this PortLocker"
        );
        let (_, guard) = self.locked.get_mut(position?)?;
        Some(&mut **guard)
    }
}

impl Drop for PortLocker<'_> {
    /// Releases the locks in lock order, as the C++ destructor does.
    fn drop(&mut self) {
        self.locked.clear();
        LOCKERS_ALIVE.with(|count| count.set(count.get().saturating_sub(1)));
    }
}

/// `SinglePortLocker`: a locker for one port.
pub struct SinglePortLocker<'a> {
    port_ref: &'a PortRef,
    locker: PortLocker<'a>,
}

impl<'a> SinglePortLocker<'a> {
    /// `SinglePortLocker(const PortRef* port_ref)`.
    ///
    /// # Panics
    ///
    /// Panics if the port reference has no port, as [`PortLocker::new`] does.
    pub fn new(port_ref: &'a PortRef) -> Self {
        let mut port_refs = [port_ref];
        Self {
            port_ref,
            locker: PortLocker::new(&mut port_refs),
        }
    }

    /// `port()`: the locked port.
    pub fn port(&self) -> Option<&Port> {
        self.locker.get_port(self.port_ref)
    }

    /// The mutable form of [`SinglePortLocker::port`].
    pub fn port_mut(&mut self) -> Option<&mut Port> {
        self.locker.get_port_mut(self.port_ref)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s1::ports_name::PortName;
    use std::sync::{Mutex, TryLockError};

    // `Port` holds user messages, which are not `Send`, so the ports are used on
    // one thread here.
    #[allow(clippy::arc_with_non_send_sync)]
    fn new_port_ref(name: PortName, next_sequence_num: u64) -> PortRef {
        let shared: SharedPort = Arc::new(Mutex::new(Port::new(next_sequence_num, 1)));
        PortRef::new(name, Some(shared))
    }

    #[test]
    fn single_locker_gives_the_port_and_holds_its_lock() {
        let port_ref = new_port_ref(PortName::new(1, 2), 7);
        let mut locker = SinglePortLocker::new(&port_ref);
        let port = locker.port().expect("the port is locked");
        assert_eq!(port.next_sequence_num_to_send, 7);
        // While the locker lives, the port's lock is held.
        let shared = port_ref.port().expect("the port reference has a port");
        assert!(matches!(shared.try_lock(), Err(TryLockError::WouldBlock)));
        locker
            .port_mut()
            .expect("the port is locked")
            .next_sequence_num_to_send = 9;
        drop(locker);
        // After the drop, the lock is free again and the change is kept.
        let guard = shared.try_lock().expect("the lock was released");
        assert_eq!(guard.next_sequence_num_to_send, 9);
    }

    #[test]
    fn locker_sorts_the_refs_by_port_address_and_locks_them_all() {
        let first = new_port_ref(PortName::new(1, 1), 1);
        let second = new_port_ref(PortName::new(1, 2), 2);
        let mut refs = [&second, &first];
        let locker = PortLocker::new(&mut refs);
        // The sequence is sorted by the port addresses, as `std::sort` does.
        let addresses: Vec<usize> = refs
            .iter()
            .map(|port_ref| lock_address(port_ref.port().expect("valid")))
            .collect();
        assert!(matches!(addresses.as_slice(), [low, high] if low < high));
        // Both ports are locked, and each one is found by its reference.
        assert_eq!(
            locker.get_port(&first).map(|p| p.next_sequence_num_to_send),
            Some(1)
        );
        assert_eq!(
            locker
                .get_port(&second)
                .map(|p| p.next_sequence_num_to_send),
            Some(2)
        );
        let first_shared = first.port().expect("valid");
        assert!(matches!(
            first_shared.try_lock(),
            Err(TryLockError::WouldBlock)
        ));
        let second_shared = second.port().expect("valid");
        assert!(matches!(
            second_shared.try_lock(),
            Err(TryLockError::WouldBlock)
        ));
    }

    #[test]
    fn locker_releases_every_lock_on_drop() {
        let first = new_port_ref(PortName::new(3, 1), 1);
        let second = new_port_ref(PortName::new(3, 2), 2);
        {
            let mut refs = [&first, &second];
            let mut locker = PortLocker::new(&mut refs);
            locker
                .get_port_mut(&second)
                .expect("locked")
                .next_sequence_num_to_send = 20;
        }
        let first_guard = first.port().expect("valid").try_lock();
        assert!(first_guard.is_ok());
        drop(first_guard);
        let second_guard = second.port().expect("valid").try_lock();
        assert_eq!(
            second_guard.map(|p| p.next_sequence_num_to_send).ok(),
            Some(20)
        );
    }

    // In the C++, asking for a port that this locker does not lock is a `DCHECK`
    // failure. In a debug build the `debug_assert` panics here. In a release
    // build the lookup gives no port.
    #[test]
    #[cfg_attr(
        debug_assertions,
        should_panic(expected = "not locked by this PortLocker")
    )]
    fn port_that_is_not_locked_is_not_found() {
        let locked = new_port_ref(PortName::new(4, 1), 1);
        let other = new_port_ref(PortName::new(4, 2), 2);
        let mut refs = [&locked];
        let port_locker = PortLocker::new(&mut refs);
        assert!(port_locker.get_port(&other).is_none());
    }

    #[test]
    fn invalid_port_reference_is_refused() {
        let invalid = PortRef::default();
        let mut refs = [&invalid];
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _locker = PortLocker::new(&mut refs);
        }));
        assert!(result.is_err());
    }

    #[test]
    fn same_port_twice_is_refused() {
        let port_ref = new_port_ref(PortName::new(5, 1), 1);
        let mut refs = [&port_ref, &port_ref];
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _locker = PortLocker::new(&mut refs);
        }));
        assert!(result.is_err());
        // The lock taken before the panic is released by the unwind. The guard
        // was dropped while panicking, so the mutex is poisoned: it is free, but
        // `try_lock` reports the poison rather than success.
        let shared = port_ref.port().expect("valid");
        assert!(!matches!(shared.try_lock(), Err(TryLockError::WouldBlock)));
        assert!(shared.lock().is_ok() || shared.is_poisoned());
    }

    #[test]
    fn assert_no_ports_locked_passes_without_a_locker() {
        PortLocker::assert_no_ports_locked_on_current_thread();
        let port_ref = new_port_ref(PortName::new(6, 1), 1);
        {
            let _locker = SinglePortLocker::new(&port_ref);
        }
        PortLocker::assert_no_ports_locked_on_current_thread();
    }
}
