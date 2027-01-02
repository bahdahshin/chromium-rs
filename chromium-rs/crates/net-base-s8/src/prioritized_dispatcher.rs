// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::PrioritizedDispatcher` from `net/base/prioritized_dispatcher.h` and
//! `net/base/prioritized_dispatcher.cc`.
//!
//! The dispatcher does not own its jobs in the C++ sense: it keeps a shared
//! reference to each queued job, and the caller keeps its own. Every method
//! takes `&self`, and the dispatcher never holds its borrow while a job runs,
//! so a job may call back into the dispatcher from `Job::start`, as in C++.
//!
//! The randomized additional capacity needs random numbers and histograms. The
//! C++ reads them from the process globals. Here [`PrioritizedDispatcher::new`]
//! uses [`SystemRandomSource`] and a histogram store of its own, and
//! [`PrioritizedDispatcher::with_random`] takes both from the caller.

use chromium_base::metrics::Histograms;
use chromium_base::token::{Random, SystemRandom};
use net_socket_s1::socket_pool_additional_capacity::{
    RandomSource, SocketPoolAdditionalCapacity, SocketPoolExpandability,
};
use sandbox_linux_s3::priority_queue::{Pointer, PriorityQueue};
use std::cell::{RefCell, RefMut};
use std::rc::Rc;

pub use sandbox_linux_s3::priority_queue::Priority;

/// `PrioritizedDispatcher::Handle`. A handle is valid while its job is queued.
pub type Handle = Pointer;

/// `PrioritizedDispatcher::Job`: a unit of work that the dispatcher starts.
/// The dispatcher never deletes a job. A job that is queued stays alive as
/// long as the dispatcher holds it.
pub trait Job {
    /// `Start`: called when the dispatcher starts the job. The job must call
    /// [`PrioritizedDispatcher::on_job_finished`] once it finishes.
    fn start(&self);
}

/// Describes the limits for the number of jobs started by the dispatcher.
///
/// For example, `total_jobs` = 30 and `reserved_slots` = `[0, 5, 10, 5]` allow
/// at most 30 running jobs in total. Jobs at priority 0 can't use slots
/// reserved for higher priorities, so they are limited to 10.
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    /// Total allowed running jobs.
    pub total_jobs: usize,
    /// Number of slots reserved for each priority and higher. The sum must be
    /// no greater than `total_jobs`.
    pub reserved_slots: Vec<usize>,
    /// Randomized capacity above `total_jobs`. Can only be non-empty if no slots
    /// are reserved.
    pub additional_capacity: SocketPoolAdditionalCapacity,
}

impl Limits {
    /// `Limits(num_priorities, total_jobs)`: no reserved slots and no
    /// additional capacity.
    pub fn new(num_priorities: Priority, total_jobs: usize) -> Self {
        Self {
            total_jobs,
            reserved_slots: vec![0; num_priorities as usize],
            additional_capacity: SocketPoolAdditionalCapacity::create_empty(),
        }
    }
}

/// A [`RandomSource`] that takes its numbers from a [`Random`] of
/// `chromium_base`.
#[derive(Clone, Debug, Default)]
pub struct BaseRandom<R: Random>(pub R);

impl<R: Random> RandomSource for BaseRandom<R> {
    fn rand_double(&mut self) -> f64 {
        self.0.double()
    }

    fn rand_bool(&mut self) -> bool {
        self.0.int_in(0, 1) == 1
    }
}

/// The random numbers of the process, as `base::RandDouble` and
/// `base::RandBool` give them.
pub type SystemRandomSource = BaseRandom<SystemRandom>;

/// The state that the dispatcher changes. It is in a `RefCell`, which is not
/// borrowed while a job starts.
struct State {
    /// Queue for jobs that need to wait for a spare slot.
    queue: PriorityQueue<Rc<dyn Job>>,
    /// Maximum total number of running jobs allowed after a job at a particular
    /// priority is started. If a greater or equal number of jobs are running,
    /// then another job cannot be started unless `additional_capacity`
    /// allows it.
    max_running_jobs: Vec<usize>,
    /// Total number of running jobs.
    num_running_jobs: usize,
    /// Randomized capacity above the last entry of `max_running_jobs`.
    additional_capacity: SocketPoolAdditionalCapacity,
    expandability: SocketPoolExpandability,
    random: Box<dyn RandomSource>,
    histograms: Histograms,
}

/// A priority-based dispatcher of jobs. Dispatch order is by priority (highest
/// first) and then FIFO. The dispatcher enforces limits on the number of running
/// jobs. It never revokes a job once started. The job must call
/// [`PrioritizedDispatcher::on_job_finished`] once it finishes in order to
/// dispatch further jobs.
///
/// This type is not thread-safe, as the underlying priority queue is not.
///
/// If `Limits::additional_capacity` is non-empty, `Limits::total_jobs` is a
/// soft cap and up to `additional_capacity.capacity()` more jobs may run, with
/// the effective limit randomized the same way as the socket pools' (see
/// [`SocketPoolAdditionalCapacity`]). This prevents one site from detecting
/// another site's activity by probing for a deterministic global limit.
pub struct PrioritizedDispatcher {
    state: RefCell<State>,
}

/// `TryAcquireSlot`: increments the number of running jobs and returns true if
/// the limits allow a job at `priority` to start.
fn try_acquire_slot(state: &mut State, priority: Priority) -> bool {
    let Some(&limit) = state.max_running_jobs.get(priority as usize) else {
        return false;
    };
    if state.num_running_jobs >= limit {
        // Above the soft cap, update `expandability` before each attempted
        // allocation.
        let soft_cap = state.max_running_jobs.last().copied().unwrap_or(0);
        let hard_cap = soft_cap.saturating_add(state.additional_capacity.capacity());
        if state.expandability == SocketPoolExpandability::Capped
            || state.additional_capacity.capacity() == 0
            || soft_cap == 0
            || state.num_running_jobs > hard_cap
        {
            return false;
        }
        state.expandability = state
            .additional_capacity
            .next_expandability_before_allocation(
                state.expandability,
                state.num_running_jobs,
                soft_cap,
                &mut *state.random,
                &state.histograms,
            );
        if state.expandability == SocketPoolExpandability::Capped {
            return false;
        }
    }
    state.num_running_jobs += 1;
    true
}

/// `MaybeDispatchJob`: if the limits allow a job at `job_priority`, removes the
/// job with `handle` from the queue and starts it. The borrow of the state is
/// released before the job starts.
fn maybe_dispatch_job(
    mut state: RefMut<'_, State>,
    handle: &Handle,
    job_priority: Priority,
) -> bool {
    if !try_acquire_slot(&mut state, job_priority) {
        return false;
    }
    let job = state.queue.erase(handle);
    drop(state);
    job.start();
    // The job is released after the borrow, in case its drop calls back.
    drop(job);
    true
}

impl PrioritizedDispatcher {
    /// Creates a dispatcher enforcing `limits` on the number of running jobs,
    /// with the system's random numbers.
    pub fn new(limits: &Limits) -> Self {
        Self::with_random(
            limits,
            Box::new(SystemRandomSource::default()),
            Histograms::default(),
        )
    }

    /// Creates a dispatcher enforcing `limits`, which takes its random numbers
    /// from `random` and records its histograms in `histograms`.
    pub fn with_random(
        limits: &Limits,
        random: Box<dyn RandomSource>,
        histograms: Histograms,
    ) -> Self {
        let num_priorities = limits.reserved_slots.len();
        let dispatcher = Self {
            state: RefCell::new(State {
                queue: PriorityQueue::new(num_priorities as Priority),
                max_running_jobs: vec![0; num_priorities],
                num_running_jobs: 0,
                additional_capacity: SocketPoolAdditionalCapacity::create_empty(),
                expandability: SocketPoolExpandability::Uncapped,
                random,
                histograms,
            }),
        };
        dispatcher.set_limits(limits);
        dispatcher
    }

    /// The number of running jobs.
    pub fn num_running_jobs(&self) -> usize {
        self.state.borrow().num_running_jobs
    }

    /// The number of queued jobs.
    pub fn num_queued_jobs(&self) -> usize {
        self.state.borrow().queue.size()
    }

    /// The number of priority levels.
    pub fn num_priorities(&self) -> usize {
        self.state.borrow().max_running_jobs.len()
    }

    /// The job that `handle` refers to, if the handle is valid.
    pub fn value_of(&self, handle: &Handle) -> Option<Rc<dyn Job>> {
        self.state.borrow().queue.value(handle).cloned()
    }

    /// Adds `job` with `priority` to the dispatcher. If the limits permit, `job`
    /// starts immediately and the result is a null handle. Otherwise the result
    /// is the handle of the queued job.
    pub fn add(&self, job: Rc<dyn Job>, priority: Priority) -> Handle {
        debug_assert!((priority as usize) < self.num_priorities());
        let mut state = self.state.borrow_mut();
        if try_acquire_slot(&mut state, priority) {
            drop(state);
            job.start();
            return Handle::default();
        }
        state.queue.insert(job, priority)
    }

    /// Just like [`Self::add`], except that the job goes to the front of the
    /// jobs with `priority`.
    pub fn add_at_head(&self, job: Rc<dyn Job>, priority: Priority) -> Handle {
        debug_assert!((priority as usize) < self.num_priorities());
        let mut state = self.state.borrow_mut();
        if try_acquire_slot(&mut state, priority) {
            drop(state);
            job.start();
            return Handle::default();
        }
        state.queue.insert_at_front(job, priority)
    }

    /// Removes the job with `handle` from the queue. Invalidates `handle`.
    pub fn cancel(&self, handle: &Handle) {
        let removed = self.state.borrow_mut().queue.erase(handle);
        drop(removed);
    }

    /// Cancels and returns the oldest-lowest-priority job, invalidating any
    /// handles to it. Returns `None` if the queue is empty.
    pub fn evict_oldest_lowest(&self) -> Option<Rc<dyn Job>> {
        let mut state = self.state.borrow_mut();
        let handle = state.queue.first_min();
        if handle.is_null() {
            return None;
        }
        Some(state.queue.erase(&handle))
    }

    /// Moves the queued job with `handle` to the end of the jobs with
    /// `priority`, and returns the updated handle. Returns a null handle if the
    /// job starts. Invalidates `handle`. Does nothing if the priority is the
    /// same.
    pub fn change_priority(&self, handle: &Handle, priority: Priority) -> Handle {
        debug_assert!(!handle.is_null());
        debug_assert!((priority as usize) < self.num_priorities());
        if handle.priority() == priority {
            return *handle;
        }
        if maybe_dispatch_job(self.state.borrow_mut(), handle, priority) {
            return Handle::default();
        }
        let mut state = self.state.borrow_mut();
        let job = state.queue.erase(handle);
        state.queue.insert(job, priority)
    }

    /// Notifies the dispatcher that a running job has finished. This may start
    /// queued jobs.
    pub fn on_job_finished(&self) {
        {
            let mut guard = self.state.borrow_mut();
            let st = &mut *guard;
            debug_assert!(st.num_running_jobs > 0);
            st.num_running_jobs = st.num_running_jobs.saturating_sub(1);
            let soft_cap = st.max_running_jobs.last().copied().unwrap_or(0);
            let capacity = st.additional_capacity.capacity();
            if st.expandability == SocketPoolExpandability::Capped
                && capacity > 0
                && soft_cap > 0
                && st.num_running_jobs <= soft_cap.saturating_add(capacity)
            {
                st.expandability = st.additional_capacity.next_expandability_after_release(
                    st.expandability,
                    st.num_running_jobs,
                    soft_cap,
                    &mut *st.random,
                    &st.histograms,
                );
            }
        }
        // Becoming uncapped may allow more than one queued job to start.
        while self.maybe_dispatch_next_job() {}
    }

    /// The limits that the dispatcher is using. This may not exactly match the
    /// limits it was created with: the number of slots reserved for the lowest
    /// priority is always 0.
    pub fn get_limits(&self) -> Limits {
        let state = self.state.borrow();
        let num_priorities = state.max_running_jobs.len();
        let total_jobs = state.max_running_jobs.last().copied().unwrap_or(0);
        let mut limits = Limits::new(num_priorities as Priority, total_jobs);
        limits.additional_capacity = state.additional_capacity;
        // The number of jobs reserved for each priority and higher. The number
        // reserved for the lowest priority or higher stays 0.
        for (slot, pair) in limits
            .reserved_slots
            .iter_mut()
            .skip(1)
            .zip(state.max_running_jobs.windows(2))
        {
            if let [lower, higher] = pair {
                *slot = higher.saturating_sub(*lower);
            }
        }
        limits
    }

    /// Updates the maximum running jobs to match `limits`, and starts jobs if the
    /// new limits allow. Does not stop running jobs if the new limits are lower.
    /// Resets the randomized limit, as `ClientSocketPool::ResetExpandability`.
    ///
    /// # Panics
    ///
    /// If `limits` has additional capacity together with reserved slots.
    pub fn set_limits(&self, limits: &Limits) {
        {
            let mut guard = self.state.borrow_mut();
            let st = &mut *guard;
            debug_assert_eq!(st.queue.num_priorities(), limits.reserved_slots.len());
            let mut total = 0usize;
            for (max, reserved) in st
                .max_running_jobs
                .iter_mut()
                .zip(limits.reserved_slots.iter())
            {
                total = total.saturating_add(*reserved);
                *max = total;
            }
            // Unreserved slots are available for all priorities.
            debug_assert!(total <= limits.total_jobs);
            let spare = limits.total_jobs.saturating_sub(total);
            for max in st.max_running_jobs.iter_mut() {
                *max = max.saturating_add(spare);
            }
            st.additional_capacity = limits.additional_capacity;
            st.expandability = SocketPoolExpandability::Uncapped;
            // Additional capacity is not supported with reserved slots.
            assert!(limits.additional_capacity.capacity() == 0 || total == 0);
        }
        // Start pending jobs, if the limits permit.
        while self.maybe_dispatch_next_job() {}
    }

    /// Sets the limits to zero for all priorities, so that no new job starts.
    pub fn set_limits_to_zero(&self) {
        let num_priorities = self.state.borrow().queue.num_priorities();
        self.set_limits(&Limits::new(num_priorities as Priority, 0));
    }

    /// The expandability of the dispatcher, for tests.
    pub fn expandability_for_testing(&self) -> SocketPoolExpandability {
        self.state.borrow().expandability
    }

    /// `MaybeDispatchNextJob`: starts the highest priority queued job if the
    /// limits permit. Returns whether a job started.
    fn maybe_dispatch_next_job(&self) -> bool {
        let state = self.state.borrow_mut();
        let handle = state.queue.first_max();
        if handle.is_null() {
            debug_assert_eq!(state.queue.size(), 0);
            return false;
        }
        let priority = handle.priority();
        maybe_dispatch_job(state, &handle, priority)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::TestRandom;
    use net_base_s2::request_priority::{RequestPriority, NUM_PRIORITIES};
    use std::cell::Cell;

    fn p(priority: RequestPriority) -> Priority {
        priority as Priority
    }

    /// A job that appends its tag to `log` when it starts, and '.' when it
    /// finishes. This confirms the order in which a sequence of jobs runs.
    struct TestJob {
        dispatcher: Rc<PrioritizedDispatcher>,
        tag: char,
        priority: Priority,
        log: Rc<RefCell<String>>,
        handle: Cell<Handle>,
        running: Cell<bool>,
    }

    impl Job for TestJob {
        fn start(&self) {
            assert!(!self.running.get());
            self.handle.set(Handle::default());
            self.running.set(true);
            self.log.borrow_mut().push(self.tag);
        }
    }

    impl TestJob {
        fn new(
            dispatcher: Rc<PrioritizedDispatcher>,
            tag: char,
            priority: Priority,
            log: Rc<RefCell<String>>,
        ) -> Rc<Self> {
            Rc::new(Self {
                dispatcher,
                tag,
                priority,
                log,
                handle: Cell::new(Handle::default()),
                running: Cell::new(false),
            })
        }

        fn is_running(&self) -> bool {
            self.running.get()
        }

        /// Whether the dispatcher's value for `handle` is this job.
        fn is_handle_of_self(&self, handle: &Handle, me: &Rc<Self>) -> bool {
            match self.dispatcher.value_of(handle) {
                Some(job) => std::ptr::addr_eq(Rc::as_ptr(&job), Rc::as_ptr(me)),
                None => false,
            }
        }

        fn add(self: &Rc<Self>, at_head: bool) {
            assert!(self.handle.get().is_null());
            assert!(!self.running.get());
            let d = &self.dispatcher;
            let num_queued = d.num_queued_jobs();
            let num_running = d.num_running_jobs();
            let job: Rc<dyn Job> = self.clone();
            let handle = if at_head {
                d.add_at_head(job, self.priority)
            } else {
                d.add(job, self.priority)
            };
            self.handle.set(handle);
            if handle.is_null() {
                assert_eq!(num_queued, d.num_queued_jobs());
                assert!(self.running.get());
                assert_eq!(num_running + 1, d.num_running_jobs());
            } else {
                assert!(!self.running.get());
                assert_eq!(self.priority, handle.priority());
                assert!(self.is_handle_of_self(&handle, self));
                assert_eq!(num_running, d.num_running_jobs());
            }
        }

        fn change_priority(self: &Rc<Self>, priority: Priority) {
            let handle = self.handle.get();
            assert!(!handle.is_null());
            assert!(!self.running.get());
            let d = &self.dispatcher;
            let num_queued = d.num_queued_jobs();
            let num_running = d.num_running_jobs();
            let handle = d.change_priority(&handle, priority);
            self.handle.set(handle);
            if handle.is_null() {
                assert!(self.running.get());
                assert_eq!(num_queued - 1, d.num_queued_jobs());
                assert_eq!(num_running + 1, d.num_running_jobs());
            } else {
                assert!(!self.running.get());
                assert_eq!(priority, handle.priority());
                assert!(self.is_handle_of_self(&handle, self));
                assert_eq!(num_queued, d.num_queued_jobs());
                assert_eq!(num_running, d.num_running_jobs());
            }
        }

        fn cancel(&self) {
            let handle = self.handle.get();
            assert!(!handle.is_null());
            assert!(!self.running.get());
            let d = &self.dispatcher;
            let num_queued = d.num_queued_jobs();
            d.cancel(&handle);
            assert_eq!(num_queued - 1, d.num_queued_jobs());
            self.handle.set(Handle::default());
        }

        fn finish(&self) {
            assert!(self.running.get());
            self.running.set(false);
            self.log.borrow_mut().push('.');
            self.dispatcher.on_job_finished();
        }
    }

    struct Fixture {
        dispatcher: Rc<PrioritizedDispatcher>,
        log: Rc<RefCell<String>>,
    }

    impl Fixture {
        /// `Prepare`. The random numbers are seeded, so each run is the same.
        fn new(limits: &Limits) -> Self {
            let random = BaseRandom(TestRandom(Cell::new(1)));
            Self {
                dispatcher: Rc::new(PrioritizedDispatcher::with_random(
                    limits,
                    Box::new(random),
                    Histograms::default(),
                )),
                log: Rc::new(RefCell::new(String::new())),
            }
        }

        fn job(&self, tag: char, priority: Priority) -> Rc<TestJob> {
            TestJob::new(self.dispatcher.clone(), tag, priority, self.log.clone())
        }

        fn add_job(&self, tag: char, priority: Priority) -> Rc<TestJob> {
            let job = self.job(tag, priority);
            job.add(false);
            job
        }

        fn add_job_at_head(&self, tag: char, priority: Priority) -> Rc<TestJob> {
            let job = self.job(tag, priority);
            job.add(true);
            job
        }

        fn expect(&self, log: &str) {
            assert_eq!(0, self.dispatcher.num_queued_jobs());
            assert_eq!(0, self.dispatcher.num_running_jobs());
            assert_eq!(log, self.log.borrow().as_str());
            self.log.borrow_mut().clear();
        }
    }

    fn limits(total_jobs: usize) -> Limits {
        Limits::new(NUM_PRIORITIES as Priority, total_jobs)
    }

    #[test]
    fn get_limits() {
        // Set non-trivial initial limits.
        let mut original_limits = limits(5);
        original_limits.reserved_slots[p(RequestPriority::Highest) as usize] = 1;
        original_limits.reserved_slots[p(RequestPriority::Low) as usize] = 2;
        let fixture = Fixture::new(&original_limits);

        // Get current limits, make sure the original limits are returned.
        let retrieved_limits = fixture.dispatcher.get_limits();
        assert_eq!(original_limits.total_jobs, retrieved_limits.total_jobs);
        assert_eq!(NUM_PRIORITIES, retrieved_limits.reserved_slots.len());
        for priority in 0..NUM_PRIORITIES {
            assert_eq!(
                original_limits.reserved_slots[priority],
                retrieved_limits.reserved_slots[priority]
            );
        }

        // Set new limits.
        let mut new_limits = limits(6);
        new_limits.reserved_slots[p(RequestPriority::Medium) as usize] = 3;
        new_limits.reserved_slots[p(RequestPriority::Lowest) as usize] = 1;
        let fixture = Fixture::new(&new_limits);

        // Get current limits, make sure the new limits are returned.
        let retrieved_limits = fixture.dispatcher.get_limits();
        assert_eq!(new_limits.total_jobs, retrieved_limits.total_jobs);
        assert_eq!(NUM_PRIORITIES, retrieved_limits.reserved_slots.len());
        for priority in 0..NUM_PRIORITIES {
            assert_eq!(
                new_limits.reserved_slots[priority],
                retrieved_limits.reserved_slots[priority]
            );
        }
    }

    #[test]
    fn add_a_fifo() {
        // Allow only one running job.
        let f = Fixture::new(&limits(1));
        let job_a = f.add_job('a', p(RequestPriority::Idle));
        let job_b = f.add_job('b', p(RequestPriority::Idle));
        let job_c = f.add_job('c', p(RequestPriority::Idle));
        let job_d = f.add_job('d', p(RequestPriority::Idle));
        assert!(job_a.is_running());
        job_a.finish();
        assert!(job_b.is_running());
        job_b.finish();
        assert!(job_c.is_running());
        job_c.finish();
        assert!(job_d.is_running());
        job_d.finish();
        f.expect("a.b.c.d.");
    }

    #[test]
    fn add_priority() {
        let f = Fixture::new(&limits(1));
        let job_a = f.add_job('a', p(RequestPriority::Idle));
        let job_b = f.add_job('b', p(RequestPriority::Medium));
        let job_c = f.add_job('c', p(RequestPriority::Highest));
        let job_d = f.add_job('d', p(RequestPriority::Highest));
        let job_e = f.add_job('e', p(RequestPriority::Medium));
        assert!(job_a.is_running());
        job_a.finish();
        assert!(job_c.is_running());
        job_c.finish();
        assert!(job_d.is_running());
        job_d.finish();
        assert!(job_b.is_running());
        job_b.finish();
        assert!(job_e.is_running());
        job_e.finish();
        f.expect("a.c.d.b.e.");
    }

    #[test]
    fn add_at_head() {
        let f = Fixture::new(&limits(1));
        let job_a = f.add_job('a', p(RequestPriority::Medium));
        let job_b = f.add_job_at_head('b', p(RequestPriority::Medium));
        let job_c = f.add_job_at_head('c', p(RequestPriority::Highest));
        let job_d = f.add_job_at_head('d', p(RequestPriority::Highest));
        let job_e = f.add_job_at_head('e', p(RequestPriority::Medium));
        let job_f = f.add_job('f', p(RequestPriority::Medium));
        assert!(job_a.is_running());
        job_a.finish();
        assert!(job_d.is_running());
        job_d.finish();
        assert!(job_c.is_running());
        job_c.finish();
        assert!(job_e.is_running());
        job_e.finish();
        assert!(job_b.is_running());
        job_b.finish();
        assert!(job_f.is_running());
        job_f.finish();
        f.expect("a.d.c.e.b.f.");
    }

    #[test]
    fn enforce_limits() {
        // Reserve 2 for HIGHEST and 1 for LOW or higher.
        // This leaves 2 for LOWEST or lower.
        let mut l = limits(5);
        l.reserved_slots[p(RequestPriority::Highest) as usize] = 2;
        l.reserved_slots[p(RequestPriority::Low) as usize] = 1;
        let f = Fixture::new(&l);

        let job_a = f.add_job('a', p(RequestPriority::Idle)); // Uses unreserved slot.
        let job_b = f.add_job('b', p(RequestPriority::Idle)); // Uses unreserved slot.
        let job_c = f.add_job('c', p(RequestPriority::Lowest)); // Must wait.
        let job_d = f.add_job('d', p(RequestPriority::Low)); // Uses reserved slot.
        let job_e = f.add_job('e', p(RequestPriority::Medium)); // Must wait.
        let job_f = f.add_job('f', p(RequestPriority::Highest)); // Uses reserved slot.
        let job_g = f.add_job('g', p(RequestPriority::Highest)); // Uses reserved slot.
        let job_h = f.add_job('h', p(RequestPriority::Highest)); // Must wait.
        assert_eq!(5, f.dispatcher.num_running_jobs());
        assert_eq!(3, f.dispatcher.num_queued_jobs());
        assert!(job_a.is_running());
        assert!(job_b.is_running());
        assert!(job_d.is_running());
        assert!(job_f.is_running());
        assert!(job_g.is_running());

        // a, b, d, f, g are running. Finish them in any order.
        job_b.finish(); // Releases h.
        job_f.finish();
        job_a.finish();
        job_g.finish(); // Releases e.
        job_d.finish();
        assert!(job_e.is_running());
        assert!(job_h.is_running());

        // h, e are running.
        job_e.finish(); // Releases c.
        assert!(job_c.is_running());
        job_c.finish();
        job_h.finish();
        f.expect("abdfg.h...e..c..");
    }

    #[test]
    fn change_priority() {
        let mut l = limits(2);
        // Reserve one slot only for HIGHEST priority requests.
        l.reserved_slots[p(RequestPriority::Highest) as usize] = 1;
        let f = Fixture::new(&l);

        let job_a = f.add_job('a', p(RequestPriority::Idle));
        let job_b = f.add_job('b', p(RequestPriority::Low));
        let job_c = f.add_job('c', p(RequestPriority::Medium));
        let job_d = f.add_job('d', p(RequestPriority::Medium));
        let job_e = f.add_job('e', p(RequestPriority::Idle));
        assert!(!job_b.is_running());
        assert!(!job_c.is_running());
        job_b.change_priority(p(RequestPriority::Medium));
        job_c.change_priority(p(RequestPriority::Low));
        assert!(job_a.is_running());
        job_a.finish();
        assert!(job_d.is_running());
        job_d.finish();
        assert!(!job_e.is_running());

        // Increasing |job_e|'s priority to HIGHEST should result in it being
        // started immediately.
        job_e.change_priority(p(RequestPriority::Highest));
        assert!(job_e.is_running());
        job_e.finish();
        assert!(job_b.is_running());
        job_b.finish();
        assert!(job_c.is_running());
        job_c.finish();
        f.expect("a.d.be..c.");
    }

    #[test]
    fn cancel() {
        let f = Fixture::new(&limits(1));
        let job_a = f.add_job('a', p(RequestPriority::Idle));
        let job_b = f.add_job('b', p(RequestPriority::Idle));
        let job_c = f.add_job('c', p(RequestPriority::Idle));
        let job_d = f.add_job('d', p(RequestPriority::Idle));
        let job_e = f.add_job('e', p(RequestPriority::Idle));
        assert!(!job_b.is_running());
        assert!(!job_d.is_running());
        job_b.cancel();
        job_d.cancel();
        assert!(job_a.is_running());
        job_a.finish();
        assert!(job_c.is_running());
        job_c.finish();
        assert!(job_e.is_running());
        job_e.finish();
        f.expect("a.c.e.");
    }

    #[test]
    fn evict() {
        let f = Fixture::new(&limits(1));
        let job_a = f.add_job('a', p(RequestPriority::Idle));
        let job_b = f.add_job('b', p(RequestPriority::Low));
        let job_c = f.add_job('c', p(RequestPriority::Highest));
        let job_d = f.add_job('d', p(RequestPriority::Low));
        let job_e = f.add_job('e', p(RequestPriority::Highest));
        let evicted = f.dispatcher.evict_oldest_lowest().expect("queued job");
        assert!(std::ptr::addr_eq(Rc::as_ptr(&evicted), Rc::as_ptr(&job_b)));
        let evicted = f.dispatcher.evict_oldest_lowest().expect("queued job");
        assert!(std::ptr::addr_eq(Rc::as_ptr(&evicted), Rc::as_ptr(&job_d)));
        assert!(job_a.is_running());
        job_a.finish();
        assert!(job_c.is_running());
        job_c.finish();
        assert!(job_e.is_running());
        job_e.finish();
        f.expect("a.c.e.");
    }

    #[test]
    fn evict_from_empty() {
        let f = Fixture::new(&limits(1));
        assert!(f.dispatcher.evict_oldest_lowest().is_none());
    }

    #[test]
    fn add_while_zero_limits() {
        let f = Fixture::new(&limits(2));
        f.dispatcher.set_limits_to_zero();
        let job_a = f.add_job('a', p(RequestPriority::Low));
        let job_b = f.add_job('b', p(RequestPriority::Medium));
        let job_c = f.add_job_at_head('c', p(RequestPriority::Medium));
        assert_eq!(0, f.dispatcher.num_running_jobs());
        assert_eq!(3, f.dispatcher.num_queued_jobs());
        f.dispatcher.set_limits(&limits(2));
        assert_eq!(2, f.dispatcher.num_running_jobs());
        assert_eq!(1, f.dispatcher.num_queued_jobs());
        assert!(job_b.is_running());
        job_b.finish();
        assert!(job_c.is_running());
        job_c.finish();
        assert!(job_a.is_running());
        job_a.finish();
        f.expect("cb.a..");
    }

    #[test]
    fn reduce_limits_while_job_queued() {
        let initial_limits = limits(2);
        let f = Fixture::new(&initial_limits);
        let job_a = f.add_job('a', p(RequestPriority::Medium));
        let job_b = f.add_job('b', p(RequestPriority::Medium));
        let job_c = f.add_job('c', p(RequestPriority::Medium));
        let job_d = f.add_job('d', p(RequestPriority::Medium));
        let job_e = f.add_job('e', p(RequestPriority::Medium));
        assert_eq!(2, f.dispatcher.num_running_jobs());
        assert_eq!(3, f.dispatcher.num_queued_jobs());

        // Reduce limits to just allow one job at a time. Running jobs should not
        // be affected.
        f.dispatcher.set_limits(&limits(1));
        assert_eq!(2, f.dispatcher.num_running_jobs());
        assert_eq!(3, f.dispatcher.num_queued_jobs());

        // Finishing a job should not result in another job starting.
        assert!(job_a.is_running());
        job_a.finish();
        assert_eq!(1, f.dispatcher.num_running_jobs());
        assert_eq!(3, f.dispatcher.num_queued_jobs());
        assert!(job_b.is_running());
        job_b.finish();
        assert_eq!(1, f.dispatcher.num_running_jobs());
        assert_eq!(2, f.dispatcher.num_queued_jobs());

        // Increasing the limits again should let c start.
        f.dispatcher.set_limits(&initial_limits);
        assert!(job_c.is_running());
        job_c.finish();
        assert!(job_d.is_running());
        job_d.finish();
        assert!(job_e.is_running());
        job_e.finish();
        f.expect("ab..cd.e..");
    }

    #[test]
    fn zero_limits_then_cancel() {
        let l = limits(1);
        let f = Fixture::new(&l);
        let job_a = f.add_job('a', p(RequestPriority::Idle));
        let job_b = f.add_job('b', p(RequestPriority::Idle));
        let job_c = f.add_job('c', p(RequestPriority::Idle));
        f.dispatcher.set_limits_to_zero();
        assert!(job_a.is_running());
        assert!(!job_b.is_running());
        assert!(!job_c.is_running());
        job_a.finish();
        assert!(!job_b.is_running());
        assert!(!job_c.is_running());

        // Cancelling b shouldn't start job c.
        job_b.cancel();
        assert!(!job_c.is_running());

        // Restoring the limits should start c.
        f.dispatcher.set_limits(&l);
        assert!(job_c.is_running());
        job_c.finish();
        f.expect("a.c.");
    }

    #[test]
    fn zero_limits_then_increase_priority() {
        let mut l = limits(2);
        l.reserved_slots[p(RequestPriority::Highest) as usize] = 1;
        let f = Fixture::new(&l);
        let job_a = f.add_job('a', p(RequestPriority::Idle));
        let job_b = f.add_job('b', p(RequestPriority::Idle));
        assert!(job_a.is_running());
        assert!(!job_b.is_running());
        f.dispatcher.set_limits_to_zero();
        job_b.change_priority(p(RequestPriority::Highest));
        assert!(!job_b.is_running());
        job_a.finish();
        assert!(!job_b.is_running());
        job_b.cancel();
        f.expect("a.");
    }

    #[test]
    fn additional_capacity_transitions() {
        // Soft cap of 2 and additional capacity of 2 (hard cap 4), with a 50%
        // transition probability between the soft and hard caps.
        let mut l = limits(2);
        l.additional_capacity =
            SocketPoolAdditionalCapacity::create_for_test(0.0, 2, 0.5, 0.0, &Histograms::default());
        let f = Fixture::new(&l);

        // Below the soft cap, jobs always start.
        let job_a = f.add_job('a', p(RequestPriority::Medium));
        let job_b = f.add_job_at_head('b', p(RequestPriority::Medium));
        assert!(job_a.is_running());
        assert!(job_b.is_running());
        assert_eq!(
            SocketPoolExpandability::Uncapped,
            f.dispatcher.expandability_for_testing()
        );

        // At the soft cap, a 3rd job may either start or be queued.
        let mut saw_uncapped = false;
        let mut saw_capped = false;
        let mut i = 0usize;
        while i < 1000 && (!saw_uncapped || !saw_capped) {
            // Resets `expandability` to `Uncapped`.
            f.dispatcher.set_limits(&l);
            let job_c = if i.is_multiple_of(2) {
                f.add_job('c', p(RequestPriority::Medium))
            } else {
                f.add_job_at_head('c', p(RequestPriority::Medium))
            };
            if job_c.is_running() {
                saw_uncapped = true;
                assert_eq!(
                    SocketPoolExpandability::Uncapped,
                    f.dispatcher.expandability_for_testing()
                );
                job_c.finish();
            } else {
                saw_capped = true;
                assert_eq!(
                    SocketPoolExpandability::Capped,
                    f.dispatcher.expandability_for_testing()
                );
                job_c.cancel();
            }
            i += 1;
        }
        assert!(saw_uncapped);
        assert!(saw_capped);
        job_a.finish();
        job_b.finish();
    }

    #[test]
    fn additional_capacity_caps_at_hard_cap() {
        // Soft cap 1, additional capacity 2 (hard cap 3), and a 0% transition
        // probability between the soft and hard caps.
        let mut l = limits(1);
        l.additional_capacity =
            SocketPoolAdditionalCapacity::create_for_test(0.0, 2, 0.0, 0.0, &Histograms::default());
        let f = Fixture::new(&l);

        let job_a = f.add_job('a', p(RequestPriority::Medium));
        let job_b = f.add_job('b', p(RequestPriority::Medium));
        let job_c = f.add_job('c', p(RequestPriority::Medium));
        assert!(job_c.is_running());
        assert_eq!(
            SocketPoolExpandability::Uncapped,
            f.dispatcher.expandability_for_testing()
        );

        // Reaching the hard cap always caps.
        let job_d = f.add_job('d', p(RequestPriority::Medium));
        let job_e = f.add_job('e', p(RequestPriority::Medium));
        assert!(!job_d.is_running());
        assert_eq!(
            SocketPoolExpandability::Capped,
            f.dispatcher.expandability_for_testing()
        );

        // Releases above the soft cap don't uncap, so nothing starts.
        job_c.finish();
        assert!(!job_d.is_running());
        assert_eq!(
            SocketPoolExpandability::Capped,
            f.dispatcher.expandability_for_testing()
        );

        // Dropping to the soft cap uncaps, which starts both queued jobs.
        job_b.finish();
        assert!(job_d.is_running());
        assert!(job_e.is_running());
        assert_eq!(
            SocketPoolExpandability::Uncapped,
            f.dispatcher.expandability_for_testing()
        );
        job_a.finish();
        job_d.finish();
        job_e.finish();
        f.expect("abc..de...");
    }

    #[test]
    fn additional_capacity_queued_jobs_keep_order() {
        // Soft cap 1, additional capacity 2 (hard cap 3), and a 100% transition
        // probability between the soft and hard caps.
        let mut l = limits(1);
        l.additional_capacity =
            SocketPoolAdditionalCapacity::create_for_test(1.0, 2, 1.0, 0.0, &Histograms::default());
        let f = Fixture::new(&l);

        let job_a = f.add_job('a', p(RequestPriority::Medium));
        let job_b = f.add_job('b', p(RequestPriority::Medium));
        assert!(!job_b.is_running());
        assert_eq!(
            SocketPoolExpandability::Capped,
            f.dispatcher.expandability_for_testing()
        );

        // Changing priority while capped doesn't start the job.
        job_b.change_priority(p(RequestPriority::Highest));
        assert!(!job_b.is_running());

        // `job_b` starts below the soft cap, and then `job_c` caps again.
        let job_c = f.add_job('c', p(RequestPriority::Medium));
        job_a.finish();
        assert!(job_b.is_running());
        assert!(!job_c.is_running());
        assert_eq!(
            SocketPoolExpandability::Capped,
            f.dispatcher.expandability_for_testing()
        );
        job_b.finish();
        assert!(job_c.is_running());
        job_c.finish();
        f.expect("a.b.c.");
    }

    #[test]
    fn additional_capacity_set_limits_resets() {
        // Soft cap 1, additional capacity 2 (hard cap 3), and a 0% transition
        // probability between the soft and hard caps.
        let mut l = limits(1);
        l.additional_capacity =
            SocketPoolAdditionalCapacity::create_for_test(0.0, 2, 0.0, 0.0, &Histograms::default());
        let f = Fixture::new(&l);

        let job_a = f.add_job('a', p(RequestPriority::Medium));
        let job_b = f.add_job('b', p(RequestPriority::Medium));
        let job_c = f.add_job('c', p(RequestPriority::Medium));
        let job_d = f.add_job('d', p(RequestPriority::Medium));
        assert!(!job_d.is_running());
        job_c.finish();
        assert!(!job_d.is_running());
        assert_eq!(
            SocketPoolExpandability::Capped,
            f.dispatcher.expandability_for_testing()
        );

        // Nothing starts while limits are zero.
        let saved_limits = f.dispatcher.get_limits();
        assert_eq!(2, saved_limits.additional_capacity.capacity());
        f.dispatcher.set_limits_to_zero();
        job_b.finish();
        assert!(!job_d.is_running());

        // Restoring limits resets `expandability`, which starts `job_d`.
        f.dispatcher.set_limits(&saved_limits);
        assert!(job_d.is_running());
        assert_eq!(
            SocketPoolExpandability::Uncapped,
            f.dispatcher.expandability_for_testing()
        );
        job_a.finish();
        job_d.finish();
        f.expect("abc..d..");
    }

    /// `ValidateAdditionalCapacityForSocketPool` of `net/socket/socket_test_util.cc`.
    /// The pool is walked back and forth between capped and uncapped 100 times,
    /// and the transition points are checked.
    fn validate_additional_capacity_for_socket_pool(
        mut request_socket: impl FnMut() -> SocketPoolExpandability,
        mut wait_for_socket_initialization: impl FnMut(),
        mut release_socket: impl FnMut() -> SocketPoolExpandability,
        mut sockets_in_use: impl FnMut() -> usize,
    ) {
        let mut total_sockets_seen_at_capping_point = 0usize;
        let mut capping_points_seen = 0usize;
        let mut minimum_sockets_seen_at_capping_point = 512usize;
        let mut maximum_sockets_seen_at_capping_point = 0usize;
        let mut total_sockets_seen_at_uncapping_point = 0usize;
        let mut uncapping_points_seen = 0usize;
        let mut minimum_sockets_seen_at_uncapping_point = 512usize;
        let mut maximum_sockets_seen_at_uncapping_point = 0usize;
        for _ in 0..100 {
            while request_socket() == SocketPoolExpandability::Uncapped {}
            wait_for_socket_initialization();
            let in_use = sockets_in_use();
            total_sockets_seen_at_capping_point += in_use;
            capping_points_seen += 1;
            minimum_sockets_seen_at_capping_point =
                minimum_sockets_seen_at_capping_point.min(in_use);
            maximum_sockets_seen_at_capping_point =
                maximum_sockets_seen_at_capping_point.max(in_use);
            while release_socket() == SocketPoolExpandability::Capped {}
            let in_use = sockets_in_use();
            total_sockets_seen_at_uncapping_point += in_use;
            uncapping_points_seen += 1;
            minimum_sockets_seen_at_uncapping_point =
                minimum_sockets_seen_at_uncapping_point.min(in_use);
            maximum_sockets_seen_at_uncapping_point =
                maximum_sockets_seen_at_uncapping_point.max(in_use);
        }
        let average_sockets_seen_at_capping_point =
            (total_sockets_seen_at_capping_point / capping_points_seen) as i64;
        let average_sockets_seen_at_uncapping_point =
            (total_sockets_seen_at_uncapping_point / uncapping_points_seen) as i64;
        let capping_range = maximum_sockets_seen_at_capping_point as i64
            - minimum_sockets_seen_at_capping_point as i64;
        let uncapping_range = maximum_sockets_seen_at_uncapping_point as i64
            - minimum_sockets_seen_at_uncapping_point as i64;
        let average_difference =
            average_sockets_seen_at_capping_point - average_sockets_seen_at_uncapping_point;

        // The pool should always uncap between 256 and 512.
        assert!(minimum_sockets_seen_at_capping_point >= 256);
        assert!(maximum_sockets_seen_at_capping_point <= 512);

        // The pool should always uncap between 255 and 511.
        assert!(minimum_sockets_seen_at_uncapping_point >= 255);
        assert!(maximum_sockets_seen_at_uncapping_point <= 511);

        // The capping range starts, averages and ends after the uncapping.
        assert!(minimum_sockets_seen_at_capping_point >= minimum_sockets_seen_at_uncapping_point);
        assert!(average_sockets_seen_at_capping_point >= average_sockets_seen_at_uncapping_point);
        assert!(maximum_sockets_seen_at_capping_point >= maximum_sockets_seen_at_uncapping_point);

        // A range of 140 to 260 for both capping and uncapping ranges.
        assert!((140..=260).contains(&capping_range));
        assert!((140..=260).contains(&uncapping_range));

        // A range 20 to 80 between the average capping and uncapping.
        assert!((20..=80).contains(&average_difference));
    }

    #[test]
    fn validate_additional_capacity() {
        let mut l = limits(256);
        l.additional_capacity = SocketPoolAdditionalCapacity::create_for_test(
            1.000000e-06,
            256,
            1.000000e-02,
            2.000000e-01,
            &Histograms::default(),
        );
        let f = Fixture::new(&l);
        let running_jobs: RefCell<Vec<Rc<TestJob>>> = RefCell::new(Vec::new());
        let dispatcher = f.dispatcher.clone();
        let log = f.log.clone();
        let request_dispatcher = f.dispatcher.clone();
        validate_additional_capacity_for_socket_pool(
            || {
                let job = TestJob::new(
                    request_dispatcher.clone(),
                    'x',
                    p(RequestPriority::Medium),
                    log.clone(),
                );
                job.add(false);
                if job.is_running() {
                    running_jobs.borrow_mut().push(job);
                } else {
                    job.cancel();
                }
                request_dispatcher.expandability_for_testing()
            },
            || {},
            || {
                let job = running_jobs.borrow_mut().pop();
                let job = job.expect("a running job");
                job.finish();
                dispatcher.expandability_for_testing()
            },
            || f.dispatcher.num_running_jobs(),
        );
        loop {
            let job = running_jobs.borrow_mut().pop();
            let Some(job) = job else { break };
            job.finish();
        }
    }

    #[test]
    #[should_panic]
    fn additional_capacity_with_reserved_slots() {
        let mut l = limits(2);
        l.reserved_slots[p(RequestPriority::Highest) as usize] = 1;
        l.additional_capacity =
            SocketPoolAdditionalCapacity::create_for_test(0.0, 2, 0.0, 0.0, &Histograms::default());
        let _ = Fixture::new(&l);
    }

    #[test]
    #[should_panic]
    fn cancel_null() {
        let f = Fixture::new(&limits(1));
        f.dispatcher.cancel(&Handle::default());
    }

    #[test]
    #[should_panic]
    fn cancel_missing() {
        let f = Fixture::new(&limits(1));
        let _job_a = f.add_job('a', p(RequestPriority::Idle));
        let job_b = f.add_job('b', p(RequestPriority::Idle));
        let handle = job_b.handle.get();
        assert!(!handle.is_null());
        f.dispatcher.cancel(&handle);
        f.dispatcher.cancel(&handle);
    }
}
