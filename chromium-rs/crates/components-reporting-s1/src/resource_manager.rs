// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/resources/resource_manager.h` and `.cc`.
//!
//! [`ResourceManager`] is thread-safe. Reservations and discards may come from
//! any thread. The callbacks that wait for resource run on one background
//! thread, which plays the role of the sequenced task runner of the C++. A
//! callback registered with [`ResourceManager::register_callback`] is posted to
//! the [`RemotePoster`] that the caller gives, as `BindPostTaskToCurrentDefault`
//! does in the C++.
//!
//! Differences from the C++:
//! - The manager is used through an `Arc`, which replaces `scoped_refptr`.
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE` is not ported: the callbacks run only on
//!   the background thread, in the order they were queued.
//! - The waiting of the callbacks is on the thread of the caller, who passes the
//!   poster, so the caller decides when they run.
//! - A moved-from [`ScopedReservation`] is the one that `std::mem::take` leaves
//!   behind, which is empty.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use chromium_base::task::RemotePoster;

/// A callback that waits for resource. It runs on the thread of the poster.
type WaitingCallback = Box<dyn FnOnce() + Send>;

/// A piece of work for the background thread of a manager.
type Job = Box<dyn FnOnce(&mut VecDeque<(u64, WaitingCallback)>) + Send>;

/// `reporting::ResourceManager`: a total amount of a resource, and the amount
/// that is in use. Reservations are made with [`ResourceManager::reserve`].
pub struct ResourceManager {
    // Remains constant in the production code, and changes only in tests.
    total: AtomicU64,
    used: AtomicU64,
    // Sends work to the background thread. The thread ends when this is
    // dropped.
    sequence: Mutex<mpsc::Sender<Job>>,
}

impl ResourceManager {
    /// Creates a manager with `total_size` of the resource.
    pub fn new(total_size: u64) -> Arc<Self> {
        Arc::new(Self {
            total: AtomicU64::new(total_size),
            used: AtomicU64::new(0),
            sequence: Mutex::new(spawn_sequence()),
        })
    }

    /// Needs to be called before attempting to allocate `size`. Returns true
    /// if the requested amount can be allocated. After that the caller can
    /// allocate it, or must call [`ResourceManager::discard`] if it decides not
    /// to.
    pub fn reserve(&self, size: u64) -> bool {
        let old_used = self.used.fetch_add(size, Ordering::SeqCst);
        if old_used.wrapping_add(size) > self.get_total() {
            self.used.fetch_sub(size, Ordering::SeqCst);
            return false;
        }
        true
    }

    /// Reverts a reservation of `size`, and arranges for the callbacks that
    /// now fit to run. Must be called after the amount is released.
    ///
    /// Panics if `size` is more than the amount in use.
    pub fn discard(self: &Arc<Self>, size: u64) {
        assert!(size <= self.get_used(), "discarding more than is in use");
        self.used.fetch_sub(size, Ordering::SeqCst);

        let manager = Arc::clone(self);
        self.post(Box::new(
            move |callbacks: &mut VecDeque<(u64, WaitingCallback)>| {
                manager.flush_callbacks(callbacks)
            },
        ));
    }

    /// Returns the total amount.
    pub fn get_total(&self) -> u64 {
        self.total.load(Ordering::SeqCst)
    }

    /// Returns the amount in use.
    pub fn get_used(&self) -> u64 {
        self.used.load(Ordering::SeqCst)
    }

    /// Registers `cb` to be posted to `poster` once `size` of the resource is
    /// available. It does not reserve the resource: once called back, the code
    /// must reserve again, and may need to register again.
    pub fn register_callback(
        self: &Arc<Self>,
        size: u64,
        poster: RemotePoster,
        cb: impl FnOnce() + Send + 'static,
    ) {
        let manager = Arc::clone(self);
        self.post(Box::new(
            move |callbacks: &mut VecDeque<(u64, WaitingCallback)>| {
                // The waiting callback posts `cb` to the poster, as the C++ does
                // with BindPostTaskToCurrentDefault.
                let waiting: WaitingCallback = Box::new(move || {
                    let _ = poster.post(cb);
                });
                callbacks.push_back((size, waiting));
                // Attempts the callbacks that fit now, which matters when the new
                // callback needs nothing to be released.
                manager.flush_callbacks(callbacks);
            },
        ));
    }

    /// Test only: sets the total amount.
    pub fn test_set_total(&self, test_total: u64) {
        self.total.store(test_total, Ordering::SeqCst);
    }

    fn post(&self, job: Job) {
        let sender = self
            .sequence
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // The thread lives as long as this manager, so the send cannot fail.
        let _ = sender.send(job);
    }

    /// Runs as many callbacks as fit in the available resource, in the queue
    /// order. Runs on the background thread only.
    fn flush_callbacks(&self, callbacks: &mut VecDeque<(u64, WaitingCallback)>) {
        // No synchronization whatsoever: the amounts may change meanwhile.
        let mut remained = self.get_total().wrapping_sub(self.get_used()) as i64;
        while remained > 0 {
            let Some((size, _)) = callbacks.front() else {
                break;
            };
            if *size > remained as u64 {
                break;
            }
            remained -= *size as i64;
            if let Some((_, cb)) = callbacks.pop_front() {
                cb();
            }
        }
    }
}

/// Starts the background thread of a manager. The thread keeps the queue of
/// waiting callbacks and runs the work in the order it was posted.
fn spawn_sequence() -> mpsc::Sender<Job> {
    let (sender, receiver) = mpsc::channel::<Job>();
    std::thread::spawn(move || {
        let mut callbacks = VecDeque::new();
        for job in receiver {
            job(&mut callbacks);
        }
    });
    sender
}

/// `reporting::ScopedReservation`: a reservation that is discarded when it is
/// dropped. Another reservation can be handed over to it with
/// [`ScopedReservation::hand_over`].
///
/// Usage: reserve, check `reserved()`, allocate, and let the reservation drop
/// at the end of the scope, which discards it.
#[derive(Default)]
pub struct ScopedReservation {
    resource_manager: Option<Arc<ResourceManager>>,
    size: Option<u64>,
}

impl ScopedReservation {
    /// Reserves `size` on `resource_manager`. Zero, or a reservation that the
    /// manager refuses, leaves the reservation unreserved.
    pub fn new(size: u64, resource_manager: Arc<ResourceManager>) -> Self {
        let mut reservation = Self {
            resource_manager: None,
            size: None,
        };
        let reserved = size != 0 && resource_manager.reserve(size);
        reservation.resource_manager = Some(resource_manager);
        if reserved {
            reservation.size = Some(size);
        }
        reservation
    }

    /// Reserves `size` on the same resource as `other_reservation`.
    pub fn new_on_same_resource(size: u64, other_reservation: &ScopedReservation) -> Self {
        let mut reservation = Self {
            resource_manager: other_reservation.resource_manager.clone(),
            size: None,
        };
        let Some(resource_manager) = &reservation.resource_manager else {
            return reservation;
        };
        if size != 0 && resource_manager.reserve(size) {
            reservation.size = Some(size);
        }
        reservation
    }

    /// Returns true if this holds a reservation.
    pub fn reserved(&self) -> bool {
        self.size.is_some()
    }

    /// Reduces the reservation to `new_size`. Returns false, and changes
    /// nothing, if there is no reservation or `new_size` is more than it.
    pub fn reduce(&mut self, new_size: u64) -> bool {
        let Some(size) = self.size else {
            return false;
        };
        let Some(resource_manager) = &self.resource_manager else {
            return false;
        };
        if size < new_size {
            return false;
        }
        resource_manager.discard(size - new_size);
        self.size = (new_size > 0).then_some(new_size);
        true
    }

    /// Adds `other` to this reservation, without assigning or releasing any
    /// reservation. Resets `other` to the unreserved state.
    ///
    /// Panics if this reservation and `other` are on different managers, or if
    /// this one has a size but no manager.
    pub fn hand_over(&mut self, other: &mut ScopedReservation) {
        match &self.resource_manager {
            Some(resource_manager) => {
                let same = other
                    .resource_manager
                    .as_ref()
                    .is_some_and(|other_manager| Arc::ptr_eq(resource_manager, other_manager));
                assert!(same, "Reservations are not related");
            }
            None => {
                assert!(!self.reserved(), "Unattached reservation may not have size");
                self.resource_manager = other.resource_manager.clone();
            }
        }
        if !other.reserved() {
            return; // Nothing changes.
        }
        let old_size = if self.reserved() {
            self.size.unwrap_or(0)
        } else {
            0
        };
        let other_size = other.size.take().unwrap_or(0);
        self.size = Some(old_size.wrapping_add(other_size));
    }
}

impl Drop for ScopedReservation {
    fn drop(&mut self) {
        if let (Some(resource_manager), Some(size)) = (&self.resource_manager, self.size) {
            resource_manager.discard(size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Condvar;
    use std::time::Duration;

    use chromium_base::task::TaskQueue;

    const MIB: u64 = 1024 * 1024;

    /// `test::TestCallbackWaiter`: counts the owners that it waits for. It
    /// starts with one owner, which `wait` gives up.
    struct CallbackWaiter {
        state: Mutex<(i64, bool)>,
        released: Condvar,
    }

    impl CallbackWaiter {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                state: Mutex::new((1, false)),
                released: Condvar::new(),
            })
        }

        fn attach(&self, more: i64) {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            assert!(state.0 > 0, "Cannot attach when already being released");
            state.0 += more;
        }

        fn signal(&self) {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            state.0 -= 1;
            if state.0 == 0 {
                state.1 = true;
                self.released.notify_all();
            }
        }

        fn owners(&self) -> i64 {
            self.state.lock().unwrap_or_else(|p| p.into_inner()).0
        }

        fn is_released(&self) -> bool {
            self.state.lock().unwrap_or_else(|p| p.into_inner()).1
        }

        /// Gives up the owner of the constructor, and waits for the others.
        fn wait(&self) {
            self.signal();
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            while !state.1 {
                let (next, timeout) = self
                    .released
                    .wait_timeout(state, Duration::from_secs(30))
                    .unwrap_or_else(|p| p.into_inner());
                assert!(!timeout.timed_out(), "the waiter timed out");
                state = next;
            }
        }
    }

    /// Runs the tasks of `queue` until `finished` holds.
    fn pump(queue: &TaskQueue, finished: impl Fn() -> bool) {
        loop {
            queue.run_until_idle();
            if finished() {
                return;
            }
            assert!(
                queue.run_until_remote_task(Duration::from_secs(30)),
                "no callback arrived"
            );
        }
    }

    /// `ResourceInterfaceTest`: a manager and a task queue for each test.
    struct Fixture {
        resource: Arc<ResourceManager>,
        queue: TaskQueue,
    }

    impl Fixture {
        fn new(total: u64) -> Self {
            let resource = ResourceManager::new(total);
            // Make sure the parameters define a reasonably large total.
            assert!(resource.get_total() >= MIB);
            Self {
                resource,
                queue: TaskQueue::default(),
            }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            // `TearDown`: nothing is left in use.
            if !std::thread::panicking() {
                assert_eq!(self.resource.get_used(), 0);
            }
        }
    }

    /// Defines a test that runs with the two totals of the C++ parameters.
    macro_rules! resource_test {
        ($name:ident, $fixture:ident => $body:block) => {
            mod $name {
                use super::*;

                #[test]
                fn total_16_mib() {
                    let $fixture = Fixture::new(16 * MIB);
                    $body
                }

                #[test]
                fn total_4_mib() {
                    let $fixture = Fixture::new(4 * MIB);
                    $body
                }
            }
        };
    }

    resource_test!(nested_reservation_test, f => {
        let resource = &f.resource;
        let mut size = resource.get_total();
        while size / 2 > 0 {
            size /= 2;
            assert!(resource.reserve(size));
        }
        while size < resource.get_total() {
            resource.discard(size);
            size *= 2;
        }
    });

    resource_test!(simultaneous_reservation_test, f => {
        let resource = &f.resource;
        let mut size = resource.get_total();
        // Schedule reservations.
        let reserve_waiter = CallbackWaiter::new();
        while size / 2 > 0 {
            size /= 2;
            reserve_waiter.attach(1);
            let manager = Arc::clone(resource);
            let waiter = Arc::clone(&reserve_waiter);
            std::thread::spawn(move || {
                assert!(manager.reserve(size));
                waiter.signal();
            });
        }
        reserve_waiter.wait();

        // Schedule discards.
        let discard_waiter = CallbackWaiter::new();
        while size < resource.get_total() {
            discard_waiter.attach(1);
            let manager = Arc::clone(resource);
            let waiter = Arc::clone(&discard_waiter);
            let discarded = size;
            std::thread::spawn(move || {
                manager.discard(discarded);
                waiter.signal();
            });
            size *= 2;
        }
        discard_waiter.wait();
    });

    resource_test!(simultaneous_scoped_reservation_test, f => {
        let resource = &f.resource;
        let mut size = resource.get_total();
        let waiter = CallbackWaiter::new();
        while size / 2 > 0 {
            size /= 2;
            waiter.attach(1);
            let manager = Arc::clone(resource);
            let done = Arc::clone(&waiter);
            let reserved_size = size;
            std::thread::spawn(move || {
                drop(ScopedReservation::new(reserved_size, manager));
                done.signal();
            });
        }
        waiter.wait();
    });

    resource_test!(move_scoped_reservation_test, f => {
        let resource = &f.resource;
        let size = resource.get_total();
        let mut scoped_reservation = ScopedReservation::new(size / 2, Arc::clone(resource));
        assert!(scoped_reservation.reserved());
        {
            // The move leaves the source empty.
            let moved_scoped_reservation = std::mem::take(&mut scoped_reservation);
            assert!(moved_scoped_reservation.reserved());
            assert!(!scoped_reservation.reserved());
        }
        assert!(!scoped_reservation.reserved());
    });

    resource_test!(scoped_reservation_basic_reduction, f => {
        let resource = &f.resource;
        let size = resource.get_total() / 2;
        let mut scoped_reservation = ScopedReservation::new(size, Arc::clone(resource));
        assert!(scoped_reservation.reserved());
        assert!(scoped_reservation.reduce(size / 2));
    });

    resource_test!(scoped_reservation_reduction_with_larger_new_size, f => {
        let resource = &f.resource;
        let size = resource.get_total() / 2;
        let mut scoped_reservation = ScopedReservation::new(size, Arc::clone(resource));
        assert!(scoped_reservation.reserved());
        assert!(!scoped_reservation.reduce(size + 1));
    });

    resource_test!(scoped_reservation_reduction_with_negative_new_size, f => {
        let resource = &f.resource;
        let size = resource.get_total() / 2;
        let mut scoped_reservation = ScopedReservation::new(size, Arc::clone(resource));
        assert!(scoped_reservation.reserved());
        // A negative size is a huge unsigned size.
        assert!(!scoped_reservation.reduce(0u64.wrapping_sub(size / 2)));
    });

    resource_test!(scoped_reservation_repeating_reductions, f => {
        let resource = &f.resource;
        let mut size = resource.get_total() / 2;
        let mut scoped_reservation = ScopedReservation::new(size, Arc::clone(resource));
        assert!(scoped_reservation.reserved());
        while size >= 2 {
            assert!(scoped_reservation.reduce(size / 2));
            size /= 2;
        }
        assert!(scoped_reservation.reduce(size / 2));
        assert!(!scoped_reservation.reserved());
    });

    resource_test!(scoped_reservation_basic_hand_over, f => {
        let resource = &f.resource;
        let size = resource.get_total() / 2;
        let mut scoped_reservation = ScopedReservation::new(size, Arc::clone(resource));
        assert!(scoped_reservation.reserved());
        {
            let mut another_reservation = ScopedReservation::new(size - 1, Arc::clone(resource));
            assert!(another_reservation.reserved());
            assert_eq!(resource.get_used(), resource.get_total() - 1);
            assert!(scoped_reservation.reserved());
            assert!(another_reservation.reserved());
            scoped_reservation.hand_over(&mut another_reservation);
            assert_eq!(resource.get_used(), resource.get_total() - 1);
        }
        // Destruction of `another_reservation` does not change the amount used.
        assert_eq!(resource.get_used(), resource.get_total() - 1);
    });

    resource_test!(scoped_reservation_repeating_hand_overs, f => {
        let resource = &f.resource;
        let mut size = resource.get_total() / 2;
        let mut scoped_reservation = ScopedReservation::new(size, Arc::clone(resource));
        assert!(scoped_reservation.reserved());
        while size >= 2 {
            let mut another_reservation = ScopedReservation::new(size / 2, Arc::clone(resource));
            scoped_reservation.hand_over(&mut another_reservation);
            size /= 2;
        }
        assert_eq!(resource.get_used(), resource.get_total() - 1);
    });

    resource_test!(scoped_reservation_repeating_copy_hand_overs, f => {
        let resource = &f.resource;
        let mut size = resource.get_total() / 2;
        let mut scoped_reservation = ScopedReservation::new(size, Arc::clone(resource));
        assert!(scoped_reservation.reserved());
        while size >= 2 {
            let mut another_reservation =
                ScopedReservation::new_on_same_resource(size / 2, &scoped_reservation);
            assert!(another_reservation.reserved());
            scoped_reservation.hand_over(&mut another_reservation);
            size /= 2;
        }
        assert_eq!(resource.get_used(), resource.get_total() - 1);
    });

    resource_test!(scoped_reservation_failure_to_copy_from_empty, f => {
        let resource = &f.resource;
        let scoped_reservation = ScopedReservation::default();
        let size = resource.get_total() / 2;
        let another_reservation = ScopedReservation::new_on_same_resource(size, &scoped_reservation);
        assert!(!another_reservation.reserved());
        assert!(!scoped_reservation.reserved());
    });

    resource_test!(scoped_reservation_repeating_hand_overs_to_empty, f => {
        let resource = &f.resource;
        let mut scoped_reservation = ScopedReservation::default();
        assert!(!scoped_reservation.reserved());
        let mut size = resource.get_total();
        while size >= 2 {
            let mut another_reservation = ScopedReservation::new(size / 2, Arc::clone(resource));
            scoped_reservation.hand_over(&mut another_reservation);
            size /= 2;
        }
        assert_eq!(resource.get_used(), resource.get_total() - 1);
    });

    resource_test!(scoped_reservation_empty_hand_over, f => {
        let resource = &f.resource;
        let size = resource.get_total() / 2;
        let mut scoped_reservation = ScopedReservation::new(size, Arc::clone(resource));
        assert!(scoped_reservation.reserved());
        {
            let mut another_reservation = ScopedReservation::new(size - 1, Arc::clone(resource));
            assert!(another_reservation.reserved());
            assert_eq!(resource.get_used(), resource.get_total() - 1);
            assert!(scoped_reservation.reserved());
            assert!(another_reservation.reserved());
            assert!(another_reservation.reduce(0));
            assert!(!another_reservation.reserved());
            scoped_reservation.hand_over(&mut another_reservation);
            assert_eq!(resource.get_used(), size);
        }
        // Destruction of `another_reservation` does not change the amount used.
        assert_eq!(resource.get_used(), size);
    });

    resource_test!(reservation_over_max_test, f => {
        let resource = &f.resource;
        assert!(!resource.reserve(resource.get_total() + 1));
        assert!(resource.reserve(resource.get_total()));
        resource.discard(resource.get_total());
    });

    /// `Actor`: reserves `size` once the resource is available, keeps it for a
    /// while, and then releases it and calls `done`. The callbacks come back to
    /// the poster of the test queue.
    struct Actor {
        size: u64,
        done: Mutex<Option<Box<dyn FnOnce() + Send>>>,
        manager: Arc<ResourceManager>,
        poster: RemotePoster,
    }

    impl Actor {
        /// Queues the start of an actor on `queue`.
        fn spawn(
            queue: &TaskQueue,
            size: u64,
            done: Box<dyn FnOnce() + Send>,
            manager: Arc<ResourceManager>,
        ) {
            let actor = Arc::new(Self {
                size,
                done: Mutex::new(Some(done)),
                manager,
                poster: queue.remote_poster(),
            });
            queue.post(move || actor.start());
        }

        fn start(self: Arc<Self>) {
            // Pretend that the reservation was unavailable: wait for it.
            self.wait_for_resource();
        }

        fn wait_for_resource(self: &Arc<Self>) {
            let actor = Arc::clone(self);
            self.manager
                .register_callback(self.size, self.poster.clone(), move || {
                    actor.on_resource_release()
                });
        }

        fn on_resource_release(self: Arc<Self>) {
            if !self.manager.reserve(self.size) {
                // Still not available: wait again.
                self.wait_for_resource();
                return;
            }
            // Reserved: release it and signal.
            let actor = Arc::clone(&self);
            let _ = self.poster.post(move || actor.execute());
        }

        fn execute(self: Arc<Self>) {
            self.manager.discard(self.size);
            let done = self.done.lock().unwrap_or_else(|p| p.into_inner()).take();
            if let Some(done) = done {
                done();
            }
        }
    }

    resource_test!(reservation_with_waits, f => {
        const ACTORS_COUNT: i64 = 64;
        let resource = &f.resource;
        // Occupy the whole resource.
        assert!(resource.reserve(resource.get_total()));
        // Create a number of actors reserving half of the total. Only two fit
        // at once; the others wait and retry after being called back.
        let waiter = CallbackWaiter::new();
        // The auto waiter owns one more, as in the C++, and the actors but one.
        waiter.attach(ACTORS_COUNT);
        for _ in 0..ACTORS_COUNT {
            let done = Arc::clone(&waiter);
            Actor::spawn(
                &f.queue,
                resource.get_total() / 2,
                Box::new(move || done.signal()),
                Arc::clone(resource),
            );
        }
        // Release the resource.
        resource.discard(resource.get_total());
        // The waiting actors are called back, finish their work, and signal.
        pump(&f.queue, || waiter.owners() == 1);
        waiter.wait();
        assert!(waiter.is_released());
    });

    resource_test!(reservation_with_waits_on_empty_reservation, f => {
        const ACTORS_COUNT: i64 = 64;
        let resource = &f.resource;
        // The same, without any reservation other than the actors.
        let waiter = CallbackWaiter::new();
        // The auto waiter owns one more, as in the C++, and the actors but one.
        waiter.attach(ACTORS_COUNT);
        for _ in 0..ACTORS_COUNT {
            let done = Arc::clone(&waiter);
            Actor::spawn(
                &f.queue,
                resource.get_total() / 2,
                Box::new(move || done.signal()),
                Arc::clone(resource),
            );
        }
        pump(&f.queue, || waiter.owners() == 1);
        waiter.wait();
        assert!(waiter.is_released());
    });
}
