// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/sync_point_manager.h` and `.cc`.
//!
//! The sync point manager keeps, for every command buffer, the fence syncs
//! that it has released, and the callbacks that wait for them. Each sequence of
//! work has a [`SyncPointOrderData`], which orders the wait commands and the
//! releases of its sequence. Each command buffer has a
//! [`SyncPointClientState`], which holds the fence sync releases.
//!
//! The C++ objects are reference counted with `scoped_refptr` and point back to
//! their manager with a raw pointer. Here they are `Arc`s, and the back pointer
//! is a `Weak`, so the manager has to be created with [`SyncPointManager::new`],
//! which returns an `Arc`.
//!
//! Differences from the C++:
//! - `base::ThreadChecker` checks and `TRACE_EVENT`s are left out.
//! - `features::IsSyncPointGraphValidationEnabled()` is read by the caller and
//!   passed to [`SyncPointManager::new`].
//! - The UMA histograms go to a [`FenceSyncHistograms`] trait. The default is
//!   [`NoHistograms`].
//! - `LOG(ERROR)` and `DLOG(ERROR)` messages are left out. `LOG(DFATAL)` and
//!   `NOTREACHED()` become `debug_assert!`, as in a debug build of the C++.
//!
//! Note on `SetSuppressFatalLogForTesting`: it takes `&self` here, because the
//! manager is shared through an `Arc`. It is an `AtomicBool`.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use gpu_command_buffer_client_s1::sync_token::{CommandBufferId, SyncToken};
use gpu_command_buffer_s1::constants::{CommandBufferNamespace, NUM_COMMAND_BUFFER_NAMESPACES};
use gpu_command_buffer_s2::sequence_id::SequenceId;

/// A closure that runs once, on the thread that releases the fence sync.
pub type ReleaseClosure = Box<dyn FnOnce() + Send>;

/// `gpu::ReleaseCause`. The values are logged to UMA, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseCause {
    /// Releases done by clients explicitly during task execution.
    ExplicitClientRelease = 0,
    /// Releases done automatically at task completion, according to task info
    /// specified by clients.
    TaskCompletionRelease = 1,
    /// Releases done forcefully to resolve invalid waits.
    ForceRelease = 2,
}

impl ReleaseCause {
    /// `ReleaseCause::kMaxValue`.
    pub const MAX_VALUE: ReleaseCause = ReleaseCause::ForceRelease;

    /// The value that the UMA histogram records.
    pub const fn as_histogram_value(self) -> i64 {
        self as i64
    }
}

/// The UMA histograms of the sync point manager, and the sampling decision that
/// `base::ShouldRecordSubsampledMetric` makes. A caller that does not record
/// metrics uses [`NoHistograms`].
pub trait FenceSyncHistograms: Send + Sync {
    /// `base::ShouldRecordSubsampledMetric(rate)`.
    fn should_record_subsampled(&self, rate: f64) -> bool;

    /// `UMA_HISTOGRAM_ENUMERATION(name, sample)`. `sample` is the enum value.
    fn record_enumeration(&self, name: &str, sample: i64);
}

/// Records nothing, and never samples.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoHistograms;

impl FenceSyncHistograms for NoHistograms {
    fn should_record_subsampled(&self, _rate: f64) -> bool {
        false
    }

    fn record_enumeration(&self, _name: &str, _sample: i64) {}
}

/// `GenerateCallbackId()`: a process-wide counter, starting at 1.
fn generate_callback_id() -> u64 {
    static NEXT_CALLBACK_ID: AtomicU64 = AtomicU64::new(1);
    NEXT_CALLBACK_ID.fetch_add(1, AtomicOrdering::Relaxed)
}

/// Locks a mutex, and goes on if another thread panicked while it was held.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The index of a namespace in the per-namespace maps.
fn namespace_index(namespace_id: CommandBufferNamespace) -> Option<usize> {
    usize::try_from(namespace_id as i32)
        .ok()
        .filter(|index| *index < NUM_COMMAND_BUFFER_NAMESPACES)
}

/// `SyncPointOrderData::OrderFence`: a wait on a release that will be forced
/// when the order number passes `order_num`.
struct OrderFence {
    order_num: u64,
    fence_release: u64,
    client_state: Arc<SyncPointClientState>,
    /// ID that is unique to the particular `SyncPointOrderData`.
    callback_id: u64,
}

impl PartialEq for OrderFence {
    fn eq(&self, other: &Self) -> bool {
        (self.order_num, self.fence_release) == (other.order_num, other.fence_release)
    }
}

impl Eq for OrderFence {}

impl PartialOrd for OrderFence {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OrderFence {
    /// The C++ queue is a `priority_queue` with `std::greater<>`, so its top is
    /// the smallest fence. `BinaryHeap` keeps the largest at the top, so the
    /// order is reversed.
    fn cmp(&self, other: &Self) -> Ordering {
        (other.order_num, other.fence_release).cmp(&(self.order_num, self.fence_release))
    }
}

/// State of a [`SyncPointOrderData`] that the lock `lock_` protects.
struct OrderState {
    destroyed: bool,
    /// Last finished IPC order number.
    processed_order_num: u64,
    /// Last unprocessed order number. Updated in `generate_unprocessed_order_number`.
    last_unprocessed_order_num: u64,
    /// Queue of unprocessed order numbers. Order numbers are enqueued in
    /// `generate_unprocessed_order_number`, and dequeued in
    /// `finish_processing_order_number`.
    unprocessed_order_nums: VecDeque<u64>,
    /// Only used when graph-based validation is disabled. See the comment in
    /// the C++ header: all order numbers `n` in the queue follow
    /// `unprocessed_order_nums.front() < n <= unprocessed_order_nums.back()`.
    order_fence_queue: BinaryHeap<OrderFence>,
}

/// `gpu::SyncPointOrderData`: the order of one sequence.
pub struct SyncPointOrderData {
    /// `sync_point_manager_`. Empty once the manager is gone.
    sync_point_manager: Weak<SyncPointManager>,
    sequence_id: SequenceId,
    /// Current IPC order number being processed. Only the processing thread
    /// writes it.
    current_order_num: AtomicU64,
    /// Whether the current order number is paused. Only the processing thread
    /// writes it.
    paused: AtomicBool,
    state: Mutex<OrderState>,
}

impl Drop for SyncPointOrderData {
    fn drop(&mut self) {
        // DCHECK(destroyed_) in the C++ destructor.
        debug_assert!(self.state().destroyed);
    }
}

impl SyncPointOrderData {
    /// The state that `lock_` protects. Its guard is the lock.
    fn state(&self) -> MutexGuard<'_, OrderState> {
        lock(&self.state)
    }

    fn new(sync_point_manager: Weak<SyncPointManager>, sequence_id: SequenceId) -> Self {
        Self {
            sync_point_manager,
            sequence_id,
            current_order_num: AtomicU64::new(0),
            paused: AtomicBool::new(false),
            state: Mutex::new(OrderState {
                destroyed: false,
                processed_order_num: 0,
                last_unprocessed_order_num: 0,
                unprocessed_order_nums: VecDeque::new(),
                order_fence_queue: BinaryHeap::new(),
            }),
        }
    }

    /// `Destroy()`: calls `SyncPointManager::RemoveSyncPointOrderData`.
    ///
    /// # Panics
    /// Debug builds panic when it is called twice, as the C++ `DCHECK` does.
    pub fn destroy(self: &Arc<Self>) {
        {
            let mut state = self.state();
            debug_assert!(!state.destroyed);
            state.destroyed = true;
            state.order_fence_queue.clear();
        }
        if let Some(manager) = self.sync_point_manager.upgrade() {
            manager.remove_sync_point_order_data(self);
        }
    }

    /// `sequence_id()`.
    pub fn sequence_id(&self) -> SequenceId {
        self.sequence_id
    }

    /// `processed_order_num()`.
    pub fn processed_order_num(&self) -> u64 {
        self.state().processed_order_num
    }

    /// `unprocessed_order_num()`: the last order number that was generated.
    pub fn unprocessed_order_num(&self) -> u64 {
        self.state().last_unprocessed_order_num
    }

    /// `current_order_num()`.
    pub fn current_order_num(&self) -> u64 {
        self.current_order_num.load(AtomicOrdering::Relaxed)
    }

    /// `IsProcessingOrderNumber()`.
    pub fn is_processing_order_number(&self) -> bool {
        !self.paused.load(AtomicOrdering::Relaxed)
            && self.current_order_num() > self.processed_order_num()
    }

    /// `GenerateUnprocessedOrderNumber()`.
    ///
    /// # Panics
    /// Debug builds panic when the order data is destroyed, as the C++ `DCHECK`
    /// does.
    pub fn generate_unprocessed_order_number(&self) -> u64 {
        // The global order number is taken under the lock, as in the C++, so
        // that the queue stays in the order in which the numbers were made.
        let manager = self.sync_point_manager.upgrade();
        let mut state = self.state();
        debug_assert!(!state.destroyed);
        let order_num = manager.map_or(0, |manager| manager.generate_order_number());
        state.last_unprocessed_order_num = order_num;
        state.unprocessed_order_nums.push_back(order_num);
        order_num
    }

    /// `BeginProcessingOrderNumber(order_num)`.
    pub fn begin_processing_order_number(&self, order_num: u64) {
        debug_assert!(order_num >= self.current_order_num());
        debug_assert!(order_num > self.processed_order_num());
        debug_assert!(order_num <= self.unprocessed_order_num());
        self.current_order_num
            .store(order_num, AtomicOrdering::Relaxed);
        self.paused.store(false, AtomicOrdering::Relaxed);
    }

    /// `PauseProcessingOrderNumber(order_num)`.
    pub fn pause_processing_order_number(&self, order_num: u64) {
        debug_assert_eq!(self.current_order_num(), order_num);
        debug_assert!(!self.paused.load(AtomicOrdering::Relaxed));
        self.paused.store(true, AtomicOrdering::Relaxed);
    }

    /// `FinishProcessingOrderNumber(order_num)`.
    pub fn finish_processing_order_number(&self, order_num: u64) {
        debug_assert_eq!(self.current_order_num(), order_num);
        debug_assert!(!self.paused.load(AtomicOrdering::Relaxed));
        let Some(manager) = self.sync_point_manager.upgrade() else {
            return;
        };
        let graph_validation = manager.graph_validation_enabled();
        let mut ensure_releases = Vec::new();
        {
            let mut state = self.state();
            debug_assert!(order_num > state.processed_order_num);
            state.processed_order_num = order_num;
            debug_assert_eq!(
                state.unprocessed_order_nums.front().copied(),
                Some(order_num)
            );
            state.unprocessed_order_nums.pop_front();
            if !graph_validation {
                let next_order_num = state.unprocessed_order_nums.front().copied().unwrap_or(0);
                loop {
                    let releasable = match state.order_fence_queue.peek() {
                        Some(top) => next_order_num == 0 || top.order_num < next_order_num,
                        None => false,
                    };
                    if !releasable {
                        break;
                    }
                    if let Some(order_fence) = state.order_fence_queue.pop() {
                        ensure_releases.push(order_fence);
                    }
                }
            }
        }
        for order_fence in ensure_releases {
            order_fence
                .client_state
                .ensure_wait_released(order_fence.fence_release, order_fence.callback_id);
        }
    }

    /// `ValidateReleaseOrderNumber()`. Returns the callback ID of the new
    /// `OrderFence` on success, and 0 on failure. The caller holds the fence
    /// lock of `client_state`.
    fn validate_release_order_number(
        &self,
        client_state: Arc<SyncPointClientState>,
        wait_order_num: u64,
        fence_release: u64,
    ) -> u64 {
        let Some(manager) = self.sync_point_manager.upgrade() else {
            return 0;
        };
        let mut state = self.state();
        if state.destroyed {
            return 0;
        }
        if manager.graph_validation_enabled() {
            return generate_callback_id();
        }
        let Some(&front) = state.unprocessed_order_nums.front() else {
            return 0;
        };
        if wait_order_num <= front {
            return 0;
        }
        let back = state.unprocessed_order_nums.back().copied().unwrap_or(0);
        let expected_order_num = back.min(wait_order_num);
        let callback_id = generate_callback_id();
        state.order_fence_queue.push(OrderFence {
            order_num: expected_order_num,
            fence_release,
            client_state,
            callback_id,
        });
        callback_id
    }
}

/// `SyncPointClientState::ReleaseCallback`: a callback that waits for a release
/// count.
struct ReleaseCallback {
    release_count: u64,
    callback_closure: ReleaseClosure,
    callback_id: u64,
}

impl PartialEq for ReleaseCallback {
    fn eq(&self, other: &Self) -> bool {
        self.release_count == other.release_count
    }
}

impl Eq for ReleaseCallback {}

impl PartialOrd for ReleaseCallback {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ReleaseCallback {
    /// Smallest release count at the top, as `std::greater<>` gives in C++.
    fn cmp(&self, other: &Self) -> Ordering {
        other.release_count.cmp(&self.release_count)
    }
}

/// State of a [`SyncPointClientState`] that `fence_sync_lock_` protects.
struct FenceSyncState {
    destroyed: bool,
    /// Current fence sync release that has been signaled.
    fence_sync_release: u64,
    /// The fence sync release that has been signaled by clients. It is always
    /// `client_fence_sync_release <= fence_sync_release`.
    client_fence_sync_release: u64,
    /// In well defined fence sync operations, fence syncs are released in order
    /// so a priority queue for callbacks is enough.
    release_callback_queue: BinaryHeap<ReleaseCallback>,
}

/// `gpu::SyncPointClientState`: the releases of one command buffer.
pub struct SyncPointClientState {
    /// `sync_point_manager_`. Empty once the manager is gone.
    sync_point_manager: Weak<SyncPointManager>,
    /// Global order data where releases will originate from.
    order_data: Arc<SyncPointOrderData>,
    /// Unique namespace and client ID pair for this sync point client.
    namespace_id: CommandBufferNamespace,
    command_buffer_id: CommandBufferId,
    /// `fence_sync_lock_`, which protects the fence sync state.
    fence_sync: Mutex<FenceSyncState>,
}

impl SyncPointClientState {
    /// The state that `fence_sync_lock_` protects. Its guard is the lock.
    fn fence_sync(&self) -> MutexGuard<'_, FenceSyncState> {
        lock(&self.fence_sync)
    }

    fn new(
        sync_point_manager: Weak<SyncPointManager>,
        order_data: Arc<SyncPointOrderData>,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
    ) -> Self {
        Self {
            sync_point_manager,
            order_data,
            namespace_id,
            command_buffer_id,
            fence_sync: Mutex::new(FenceSyncState {
                destroyed: false,
                fence_sync_release: 0,
                client_fence_sync_release: 0,
                release_callback_queue: BinaryHeap::new(),
            }),
        }
    }

    /// `Destroy()`: calls `SyncPointManager::DestroySyncPointClientState`.
    pub fn destroy(self: &Arc<Self>) {
        if let Some(manager) = self.sync_point_manager.upgrade() {
            manager.destroy_sync_point_client_state(self);
        }
    }

    /// `namespace_id()`.
    pub fn namespace_id(&self) -> CommandBufferNamespace {
        self.namespace_id
    }

    /// `command_buffer_id()`.
    pub fn command_buffer_id(&self) -> CommandBufferId {
        self.command_buffer_id
    }

    /// `sequence_id()`: the sequence of the order data.
    pub fn sequence_id(&self) -> SequenceId {
        self.order_data.sequence_id()
    }

    /// `DestroyAndReturnCallbacks()`. The callbacks are returned so that the
    /// caller runs them without holding the lock.
    fn destroy_and_return_callbacks(&self) -> Vec<ReleaseClosure> {
        let mut state = self.fence_sync();
        debug_assert!(!state.destroyed);
        state.destroyed = true;
        let mut callbacks = Vec::with_capacity(state.release_callback_queue.len());
        while let Some(release_callback) = state.release_callback_queue.pop() {
            callbacks.push(release_callback.callback_closure);
        }
        state.fence_sync_release = u64::MAX;
        callbacks
    }

    /// `IsFenceSyncReleased(release)`.
    pub fn is_fence_sync_released(&self, release: u64) -> bool {
        release <= self.fence_sync().fence_sync_release
    }

    /// `WaitForRelease(release, wait_order_num, callback)`: queues the callback
    /// to run when the release happens. Returns false if the release has
    /// already happened, or if the wait is not valid.
    pub fn wait_for_release(
        self: &Arc<Self>,
        release: u64,
        wait_order_num: u64,
        callback: ReleaseClosure,
    ) -> bool {
        let mut state = self.fence_sync();
        if release <= state.fence_sync_release {
            return false;
        }
        let callback_id = self.order_data.validate_release_order_number(
            Arc::clone(self),
            wait_order_num,
            release,
        );
        if callback_id != 0 {
            state.release_callback_queue.push(ReleaseCallback {
                release_count: release,
                callback_closure: callback,
                callback_id,
            });
            return true;
        }
        false
    }

    /// `EnsureWaitReleased(release, callback_id)`: releases the callbacks that
    /// wait on `release` with `callback_id`, without releasing the fence sync.
    pub fn ensure_wait_released(&self, release: u64, callback_id: u64) {
        debug_assert!(!self.graph_validation());
        let callback = {
            let mut state = self.fence_sync();
            if release <= state.fence_sync_release {
                return;
            }
            let mut found = None;
            let mut popped_callbacks = Vec::new();
            while let Some(top) = state.release_callback_queue.peek() {
                if top.release_count > release {
                    break;
                }
                if let Some(top_item) = state.release_callback_queue.pop() {
                    if top_item.release_count == release && top_item.callback_id == callback_id {
                        found = Some(top_item.callback_closure);
                    } else {
                        popped_callbacks.push(top_item);
                    }
                }
            }
            for popped_callback in popped_callbacks {
                state.release_callback_queue.push(popped_callback);
            }
            found
        };
        if let Some(callback) = callback {
            callback();
        }
    }

    fn graph_validation(&self) -> bool {
        self.sync_point_manager
            .upgrade()
            .map(|manager| manager.graph_validation_enabled())
            .unwrap_or(false)
    }

    /// `EnsureFenceSyncReleased(release, cause)`: releases the fence sync up to
    /// `release`, and runs the callbacks that wait on it.
    pub fn ensure_fence_sync_released(&self, release: u64, cause: ReleaseCause) {
        let suppress_fatal_log = self
            .sync_point_manager
            .upgrade()
            .map(|manager| manager.suppress_fatal_log_for_testing())
            .unwrap_or(false);
        let callback_list = {
            let mut state = self.fence_sync();
            if (cause == ReleaseCause::ExplicitClientRelease
                && release <= state.client_fence_sync_release)
                || (cause == ReleaseCause::TaskCompletionRelease
                    && release < state.client_fence_sync_release)
            {
                // LOG(DFATAL): fatal in a debug build, unless a test suppresses it.
                debug_assert!(
                    suppress_fatal_log,
                    "Client attempted to release a fence sync that has been released."
                );
            }
            if cause == ReleaseCause::ExplicitClientRelease
                || cause == ReleaseCause::TaskCompletionRelease
            {
                state.client_fence_sync_release = release;
            }
            if release <= state.fence_sync_release {
                debug_assert!(state
                    .release_callback_queue
                    .peek()
                    .map(|top| top.release_count > release)
                    .unwrap_or(true));
                return;
            }
            state.fence_sync_release = release;
            let mut callback_list = Vec::new();
            while let Some(top) = state.release_callback_queue.peek() {
                if top.release_count > release {
                    break;
                }
                if let Some(release_callback) = state.release_callback_queue.pop() {
                    callback_list.push(release_callback);
                }
            }
            callback_list
        };
        for callback in callback_list {
            (callback.callback_closure)();
        }
    }
}

impl Drop for SyncPointClientState {
    fn drop(&mut self) {
        // DCHECK_EQ(UINT64_MAX, fence_sync_release_). The state is only
        // destroyed after `destroy_and_return_callbacks`.
        let released = self.fence_sync().fence_sync_release;
        debug_assert_eq!(released, u64::MAX);
    }
}

/// State of a [`SyncPointManager`] that `lock_` protects.
struct ManagerState {
    /// Map of command buffer ID to client state for each namespace.
    client_state_maps:
        [BTreeMap<CommandBufferId, Arc<SyncPointClientState>>; NUM_COMMAND_BUFFER_NAMESPACES],
    /// Map of sequence ID to order data. The key is the unsafe value of the ID.
    order_data_map: BTreeMap<u32, Arc<SyncPointOrderData>>,
    /// `sequence_id_generator_`. The first ID that it generates is 1.
    next_sequence_id: u32,
}

/// `gpu::SyncPointManager`: manages the sync points, which allow cross-channel
/// synchronization.
pub struct SyncPointManager {
    self_ref: Weak<SyncPointManager>,
    /// Order number is global for all clients. The first one is 1.
    next_order_num: AtomicU64,
    /// Protects the maps.
    state: Mutex<ManagerState>,
    graph_validation_enabled: bool,
    suppress_fatal_log_for_testing: AtomicBool,
    histograms: Box<dyn FenceSyncHistograms>,
}

impl Drop for SyncPointManager {
    fn drop(&mut self) {
        // DCHECKs of the C++ destructor: no order data and no client state left.
        let state = lock(&self.state);
        debug_assert!(state.order_data_map.is_empty());
        debug_assert!(state.client_state_maps.iter().all(BTreeMap::is_empty));
    }
}

impl SyncPointManager {
    /// `SyncPointManager()`. `graph_validation_enabled` is the value of
    /// `features::IsSyncPointGraphValidationEnabled()`, which the caller reads.
    pub fn new(graph_validation_enabled: bool) -> Arc<Self> {
        Self::with_histograms(graph_validation_enabled, Box::new(NoHistograms))
    }

    /// `SyncPointManager()` with the UMA histograms that `histograms` gets.
    pub fn with_histograms(
        graph_validation_enabled: bool,
        histograms: Box<dyn FenceSyncHistograms>,
    ) -> Arc<Self> {
        Arc::new_cyclic(|self_ref| Self {
            self_ref: self_ref.clone(),
            next_order_num: AtomicU64::new(1),
            state: Mutex::new(ManagerState {
                client_state_maps: std::array::from_fn(|_| BTreeMap::new()),
                order_data_map: BTreeMap::new(),
                next_sequence_id: 1,
            }),
            graph_validation_enabled,
            suppress_fatal_log_for_testing: AtomicBool::new(false),
            histograms,
        })
    }

    /// `CreateSyncPointOrderData()`.
    pub fn create_sync_point_order_data(&self) -> Arc<SyncPointOrderData> {
        let mut state = lock(&self.state);
        let sequence_id = SequenceId::from_unsafe_value(state.next_sequence_id);
        state.next_sequence_id = state.next_sequence_id.wrapping_add(1);
        let order_data = Arc::new(SyncPointOrderData::new(self.self_ref.clone(), sequence_id));
        let key = sequence_id.get_unsafe_value();
        debug_assert!(!state.order_data_map.contains_key(&key));
        state.order_data_map.insert(key, Arc::clone(&order_data));
        order_data
    }

    /// `CreateSyncPointClientState(namespace_id, command_buffer_id, sequence_id)`.
    ///
    /// # Panics
    /// Panics if there is no order data for `sequence_id`, or if the command
    /// buffer already has a client state in the namespace. These are `CHECK`s in
    /// the C++.
    pub fn create_sync_point_client_state(
        &self,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
        sequence_id: SequenceId,
    ) -> Arc<SyncPointClientState> {
        let mut state = lock(&self.state);
        let Some(order_data) = self.get_sync_point_order_data(&state, sequence_id) else {
            panic!("CHECK failed: no order data for the sequence");
        };
        let client_state = Arc::new(SyncPointClientState::new(
            self.self_ref.clone(),
            order_data,
            namespace_id,
            command_buffer_id,
        ));
        let Some(index) = namespace_index(namespace_id) else {
            panic!("invalid command buffer namespace");
        };
        let inserted = match state.client_state_maps.get_mut(index) {
            Some(map) => match map.entry(command_buffer_id) {
                std::collections::btree_map::Entry::Occupied(_) => false,
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert(Arc::clone(&client_state));
                    true
                }
            },
            None => false,
        };
        assert!(inserted, "client state already exists");
        client_state
    }

    /// `DestroySyncPointClientState(client_state)`. Removes the state from the
    /// maps, and then runs the callbacks that were still waiting on it.
    pub fn destroy_sync_point_client_state(&self, client_state: &Arc<SyncPointClientState>) {
        let callbacks = {
            let mut state = lock(&self.state);
            let callbacks = client_state.destroy_and_return_callbacks();
            if let Some(index) = namespace_index(client_state.namespace_id) {
                if let Some(map) = state.client_state_maps.get_mut(index) {
                    debug_assert!(map.contains_key(&client_state.command_buffer_id));
                    map.remove(&client_state.command_buffer_id);
                }
            }
            callbacks
        };
        for closure in callbacks {
            closure();
        }
    }

    /// `RemoveSyncPointOrderData(order_data)`: removes it from the order map.
    pub fn remove_sync_point_order_data(&self, order_data: &Arc<SyncPointOrderData>) {
        let mut state = lock(&self.state);
        debug_assert!(lock(&order_data.state).destroyed);
        let removed = state
            .order_data_map
            .remove(&order_data.sequence_id.get_unsafe_value());
        debug_assert!(removed.is_some());
    }

    /// `IsSyncTokenReleased(sync_token)`. Returns true if the sync token has been
    /// released, or if the command buffer does not exist.
    pub fn is_sync_token_released(&self, sync_token: &SyncToken) -> bool {
        let state = lock(&self.state);
        match self.get_sync_point_client_state(
            &state,
            sync_token.namespace_id(),
            sync_token.command_buffer_id(),
        ) {
            Some(release_state) => release_state.is_fence_sync_released(sync_token.release_count()),
            None => true,
        }
    }

    /// `GetSyncTokenReleaseSequenceId(sync_token)`: the sequence that releases
    /// the token. The default ID if there is none.
    pub fn get_sync_token_release_sequence_id(&self, sync_token: &SyncToken) -> SequenceId {
        let state = lock(&self.state);
        self.get_sync_token_release_sequence_id_internal(&state, sync_token)
    }

    fn get_sync_token_release_sequence_id_internal(
        &self,
        state: &ManagerState,
        sync_token: &SyncToken,
    ) -> SequenceId {
        match self.get_sync_point_client_state(
            state,
            sync_token.namespace_id(),
            sync_token.command_buffer_id(),
        ) {
            Some(client_state) => client_state.sequence_id(),
            None => default_sequence_id(),
        }
    }

    /// `GetProcessedOrderNum()`: the largest processed order number of all the
    /// sequences.
    pub fn get_processed_order_num(&self) -> u64 {
        let state = lock(&self.state);
        state
            .order_data_map
            .values()
            .map(|order_data| order_data.processed_order_num())
            .fold(0, u64::max)
    }

    /// `GetUnprocessedOrderNum()`: the largest generated order number of all the
    /// sequences.
    pub fn get_unprocessed_order_num(&self) -> u64 {
        let state = lock(&self.state);
        state
            .order_data_map
            .values()
            .map(|order_data| order_data.unprocessed_order_num())
            .fold(0, u64::max)
    }

    /// `Wait(sync_token, sequence_id, wait_order_num, callback)`. If the wait is
    /// valid, the callback is queued to run when the sync point is released. If
    /// the wait is not valid, the callback is not run and this returns false.
    ///
    /// Note: only to be used to implement `gpu::TaskGraph` and its executors.
    pub fn wait(
        &self,
        sync_token: &SyncToken,
        sequence_id: SequenceId,
        wait_order_num: u64,
        callback: ReleaseClosure,
    ) -> bool {
        let state = lock(&self.state);
        if sequence_id == self.get_sync_token_release_sequence_id_internal(&state, sync_token) {
            return false;
        }
        let Some(release_state) = self.get_sync_point_client_state(
            &state,
            sync_token.namespace_id(),
            sync_token.command_buffer_id(),
        ) else {
            return false;
        };
        release_state.wait_for_release(sync_token.release_count(), wait_order_num, callback)
    }

    /// `GenerateOrderNumber()`, used by the order data.
    pub fn generate_order_number(&self) -> u64 {
        self.next_order_num.fetch_add(1, AtomicOrdering::Relaxed)
    }

    /// `EnsureFenceSyncReleased(release, cause)`: ensures the release count of
    /// the command buffer reaches `release`.
    ///
    /// Note: only to be used to implement `gpu::TaskGraph` and its executors.
    pub fn ensure_fence_sync_released(&self, release: &SyncToken, cause: ReleaseCause) {
        let client_state = {
            let state = lock(&self.state);
            if self.histograms.should_record_subsampled(0.01) {
                let name = if self.graph_validation_enabled {
                    "GPU.FenceSyncRelease.GraphValidation.Cause"
                } else {
                    "GPU.FenceSyncRelease.OrderValidation.Cause"
                };
                self.histograms
                    .record_enumeration(name, cause.as_histogram_value());
            }
            if cause == ReleaseCause::ForceRelease {
                if self.graph_validation_enabled {
                    self.histograms.record_enumeration(
                        "GPU.FenceSyncRelease.GraphValidation.ForceReleaseNamespace",
                        release.namespace_id() as i64,
                    );
                } else {
                    // NOTREACHED(): ForceRelease is only used in graph-based validation.
                    debug_assert!(
                        false,
                        "ReleaseCause::kForceRelease is only used in graph-based validation."
                    );
                }
            }
            self.get_sync_point_client_state(
                &state,
                release.namespace_id(),
                release.command_buffer_id(),
            )
        };
        if let Some(client_state) = client_state {
            client_state.ensure_fence_sync_released(release.release_count(), cause);
        }
    }

    /// `graph_validation_enabled()`: whether the task graph validates the waits.
    pub fn graph_validation_enabled(&self) -> bool {
        self.graph_validation_enabled
    }

    /// `set_suppress_fatal_log_for_testing()`. Tests that submit invalid
    /// releases set this, so that the `LOG(DFATAL)` does not fail them.
    pub fn set_suppress_fatal_log_for_testing(&self) {
        self.suppress_fatal_log_for_testing
            .store(true, AtomicOrdering::Relaxed);
    }

    /// `suppress_fatal_log_for_testing()`.
    pub fn suppress_fatal_log_for_testing(&self) -> bool {
        self.suppress_fatal_log_for_testing
            .load(AtomicOrdering::Relaxed)
    }

    /// `GetSyncPointClientState(namespace_id, command_buffer_id)`. The caller
    /// holds the lock.
    fn get_sync_point_client_state(
        &self,
        state: &ManagerState,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
    ) -> Option<Arc<SyncPointClientState>> {
        let index = namespace_index(namespace_id)?;
        state
            .client_state_maps
            .get(index)?
            .get(&command_buffer_id)
            .cloned()
    }

    /// `GetSyncPointOrderData(sequence_id)`. The caller holds the lock.
    fn get_sync_point_order_data(
        &self,
        state: &ManagerState,
        sequence_id: SequenceId,
    ) -> Option<Arc<SyncPointOrderData>> {
        state
            .order_data_map
            .get(&sequence_id.get_unsafe_value())
            .cloned()
    }
}

/// The default `SequenceId()`, which is the invalid value 0.
fn default_sequence_id() -> SequenceId {
    SequenceId::from_unsafe_value(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicI32;

    const GPU_IO: CommandBufferNamespace = CommandBufferNamespace::GPU_IO;

    /// `SyncPointManagerTest::SetIntegerFunction`, as a closure that writes
    /// `value` into `test` when it runs.
    fn set_integer(test: &Arc<AtomicI32>, value: i32) -> ReleaseClosure {
        let test = Arc::clone(test);
        Box::new(move || test.store(value, AtomicOrdering::SeqCst))
    }

    fn int_cell(value: i32) -> Arc<AtomicI32> {
        Arc::new(AtomicI32::new(value))
    }

    /// `SyncPointStream`: an order data and a client state, with the order
    /// numbers that were allocated and not yet finished.
    struct SyncPointStream {
        order_data: Arc<SyncPointOrderData>,
        client_state: Option<Arc<SyncPointClientState>>,
        order_numbers: VecDeque<u64>,
        sync_point_manager: Arc<SyncPointManager>,
    }

    impl SyncPointStream {
        fn new(
            manager: &Arc<SyncPointManager>,
            namespace_id: CommandBufferNamespace,
            id: CommandBufferId,
        ) -> Self {
            let order_data = manager.create_sync_point_order_data();
            let client_state =
                manager.create_sync_point_client_state(namespace_id, id, order_data.sequence_id());
            Self {
                order_data,
                client_state: Some(client_state),
                order_numbers: VecDeque::new(),
                sync_point_manager: Arc::clone(manager),
            }
        }

        fn allocate_order_num(&mut self) {
            let order_num = self.order_data.generate_unprocessed_order_number();
            self.order_numbers.push_back(order_num);
        }

        fn begin_processing(&self) {
            let Some(&front) = self.order_numbers.front() else {
                panic!("no order number allocated");
            };
            self.order_data.begin_processing_order_number(front);
        }

        fn wait(&self, sync_token: &SyncToken, closure: ReleaseClosure) -> bool {
            self.sync_point_manager.wait(
                sync_token,
                self.order_data.sequence_id(),
                self.order_data.current_order_num(),
                closure,
            )
        }

        fn end_processing(&mut self) {
            let Some(front) = self.order_numbers.pop_front() else {
                panic!("no order number allocated");
            };
            self.order_data.finish_processing_order_number(front);
        }
    }

    impl Drop for SyncPointStream {
        fn drop(&mut self) {
            self.order_data.destroy();
            if let Some(client_state) = self.client_state.take() {
                client_state.destroy();
            }
        }
    }

    /// `SyncPointManagerTest::SetUp()`: the manager with the given validation.
    fn new_manager(graph_validation: bool) -> Arc<SyncPointManager> {
        let manager = SyncPointManager::new(graph_validation);
        assert_eq!(graph_validation, manager.graph_validation_enabled());
        manager
    }

    macro_rules! param_test {
        ($body:ident, $order_test:ident, $graph_test:ident) => {
            #[test]
            fn $order_test() {
                $body(false);
            }

            #[test]
            fn $graph_test() {
                $body(true);
            }
        };
    }

    fn basic_sync_point_order_data_test(graph: bool) {
        let manager = new_manager(graph);
        let order_data = manager.create_sync_point_order_data();
        assert_eq!(0, order_data.current_order_num());
        assert_eq!(0, order_data.processed_order_num());
        assert_eq!(0, order_data.unprocessed_order_num());

        let order_num = order_data.generate_unprocessed_order_number();
        assert_eq!(1, order_num);
        assert_eq!(0, order_data.current_order_num());
        assert_eq!(0, order_data.processed_order_num());
        assert_eq!(order_num, order_data.unprocessed_order_num());

        order_data.begin_processing_order_number(order_num);
        assert_eq!(order_num, order_data.current_order_num());
        assert_eq!(0, order_data.processed_order_num());
        assert_eq!(order_num, order_data.unprocessed_order_num());
        assert!(order_data.is_processing_order_number());

        order_data.pause_processing_order_number(order_num);
        assert!(!order_data.is_processing_order_number());
        order_data.begin_processing_order_number(order_num);
        assert!(order_data.is_processing_order_number());

        order_data.finish_processing_order_number(order_num);
        assert_eq!(order_num, order_data.current_order_num());
        assert_eq!(order_num, order_data.processed_order_num());
        assert_eq!(order_num, order_data.unprocessed_order_num());
        assert!(!order_data.is_processing_order_number());
        order_data.destroy();
    }
    param_test!(
        basic_sync_point_order_data_test,
        basic_sync_point_order_data_test_order_validation,
        basic_sync_point_order_data_test_graph_validation
    );

    fn basic_fence_sync_release(graph: bool) {
        let manager = new_manager(graph);
        let kbuffer_id = CommandBufferId::from_unsafe_value(0x123);
        let sync_token = SyncToken::new(GPU_IO, kbuffer_id, 1);
        // Can't wait for sync token before client is registered.
        assert!(manager.is_sync_token_released(&sync_token));

        let mut stream = SyncPointStream::new(&manager, GPU_IO, kbuffer_id);
        stream.allocate_order_num();
        assert!(!manager.is_sync_token_released(&sync_token));
        stream.order_data.begin_processing_order_number(1);
        manager.ensure_fence_sync_released(&sync_token, ReleaseCause::ExplicitClientRelease);
        stream.order_data.finish_processing_order_number(1);
        assert!(manager.is_sync_token_released(&sync_token));
    }
    param_test!(
        basic_fence_sync_release,
        basic_fence_sync_release_order_validation,
        basic_fence_sync_release_graph_validation
    );

    fn out_of_order_sync_token_release(graph: bool) {
        let manager = new_manager(graph);
        manager.set_suppress_fatal_log_for_testing();
        let kbuffer_id = CommandBufferId::from_unsafe_value(0x123);
        let sync_token_1 = SyncToken::new(GPU_IO, kbuffer_id, 2);
        let sync_token_2 = SyncToken::new(GPU_IO, kbuffer_id, 1);

        let mut stream = SyncPointStream::new(&manager, GPU_IO, kbuffer_id);
        stream.allocate_order_num();
        stream.allocate_order_num();
        assert!(!manager.is_sync_token_released(&sync_token_1));
        assert!(!manager.is_sync_token_released(&sync_token_2));

        // Releasing the first sync token also releases the second because the
        // first token's release count is larger.
        stream.order_data.begin_processing_order_number(1);
        manager.ensure_fence_sync_released(&sync_token_1, ReleaseCause::ExplicitClientRelease);
        stream.order_data.finish_processing_order_number(1);
        assert!(manager.is_sync_token_released(&sync_token_1));
        assert!(manager.is_sync_token_released(&sync_token_2));

        // Releasing the second token should be a no-op.
        stream.order_data.begin_processing_order_number(2);
        manager.ensure_fence_sync_released(&sync_token_2, ReleaseCause::ExplicitClientRelease);
        stream.order_data.finish_processing_order_number(2);
        assert!(manager.is_sync_token_released(&sync_token_1));
        assert!(manager.is_sync_token_released(&sync_token_2));
    }
    param_test!(
        out_of_order_sync_token_release,
        out_of_order_sync_token_release_order_validation,
        out_of_order_sync_token_release_graph_validation
    );

    fn multiple_clients_per_order_data(graph: bool) {
        let manager = new_manager(graph);
        let buffer_id_1 = CommandBufferId::from_unsafe_value(0x123);
        let buffer_id_2 = CommandBufferId::from_unsafe_value(0x234);
        let mut stream1 = SyncPointStream::new(&manager, GPU_IO, buffer_id_1);
        let mut stream2 = SyncPointStream::new(&manager, GPU_IO, buffer_id_2);
        let sync_token1 = SyncToken::new(GPU_IO, buffer_id_1, 1);
        stream1.allocate_order_num();
        let sync_token2 = SyncToken::new(GPU_IO, buffer_id_2, 1);
        stream2.allocate_order_num();
        assert!(!manager.is_sync_token_released(&sync_token1));
        assert!(!manager.is_sync_token_released(&sync_token2));

        stream1.order_data.begin_processing_order_number(1);
        manager.ensure_fence_sync_released(&sync_token1, ReleaseCause::ExplicitClientRelease);
        stream1.order_data.finish_processing_order_number(1);
        assert!(manager.is_sync_token_released(&sync_token1));
        assert!(!manager.is_sync_token_released(&sync_token2));
    }
    param_test!(
        multiple_clients_per_order_data,
        multiple_clients_per_order_data_order_validation,
        multiple_clients_per_order_data_graph_validation
    );

    fn basic_fence_sync_wait_release(graph: bool) {
        let manager = new_manager(graph);
        let release_buffer = CommandBufferId::from_unsafe_value(0x123);
        let wait_buffer = CommandBufferId::from_unsafe_value(0x234);
        let mut release_stream = SyncPointStream::new(&manager, GPU_IO, release_buffer);
        let mut wait_stream = SyncPointStream::new(&manager, GPU_IO, wait_buffer);
        release_stream.allocate_order_num();
        wait_stream.allocate_order_num();
        let sync_token = SyncToken::new(GPU_IO, release_buffer, 1);

        wait_stream.begin_processing();
        let test_num = int_cell(10);
        let valid_wait = wait_stream.wait(&sync_token, set_integer(&test_num, 123));
        assert!(valid_wait);
        assert_eq!(10, test_num.load(AtomicOrdering::SeqCst));
        assert!(!manager.is_sync_token_released(&sync_token));

        release_stream.begin_processing();
        manager.ensure_fence_sync_released(&sync_token, ReleaseCause::ExplicitClientRelease);
        assert_eq!(123, test_num.load(AtomicOrdering::SeqCst));
        assert!(manager.is_sync_token_released(&sync_token));
    }
    param_test!(
        basic_fence_sync_wait_release,
        basic_fence_sync_wait_release_order_validation,
        basic_fence_sync_wait_release_graph_validation
    );

    fn wait_with_out_of_order_sync_token_release(graph: bool) {
        let manager = new_manager(graph);
        manager.set_suppress_fatal_log_for_testing();
        let release_buffer = CommandBufferId::from_unsafe_value(0x123);
        let wait_buffer = CommandBufferId::from_unsafe_value(0x234);
        let test_num_1 = int_cell(10);
        let test_num_2 = int_cell(10);
        let test_num_3 = int_cell(10);
        let mut release_stream = SyncPointStream::new(&manager, GPU_IO, release_buffer);
        let mut wait_stream = SyncPointStream::new(&manager, GPU_IO, wait_buffer);
        release_stream.allocate_order_num();
        let sync_token_1 = SyncToken::new(GPU_IO, release_buffer, 2);
        release_stream.allocate_order_num();
        let sync_token_2 = SyncToken::new(GPU_IO, release_buffer, 1);
        release_stream.allocate_order_num();
        let sync_token_3 = SyncToken::new(GPU_IO, release_buffer, 3);
        wait_stream.allocate_order_num();

        wait_stream.begin_processing();
        let valid_wait = wait_stream.wait(&sync_token_1, set_integer(&test_num_1, 123));
        assert!(valid_wait);
        assert_eq!(10, test_num_1.load(AtomicOrdering::SeqCst));
        assert!(!manager.is_sync_token_released(&sync_token_1));
        wait_stream.end_processing();
        wait_stream.allocate_order_num();
        wait_stream.begin_processing();
        let valid_wait = wait_stream.wait(&sync_token_2, set_integer(&test_num_2, 123));
        assert!(valid_wait);
        assert_eq!(10, test_num_2.load(AtomicOrdering::SeqCst));
        assert!(!manager.is_sync_token_released(&sync_token_2));
        wait_stream.end_processing();
        wait_stream.allocate_order_num();
        wait_stream.begin_processing();
        let valid_wait = wait_stream.wait(&sync_token_3, set_integer(&test_num_3, 123));
        assert!(valid_wait);
        assert_eq!(10, test_num_3.load(AtomicOrdering::SeqCst));
        assert!(!manager.is_sync_token_released(&sync_token_3));
        wait_stream.end_processing();

        // Releasing the first sync token should release the second one. Then,
        // releasing the second one should be a no-op.
        release_stream.begin_processing();
        manager.ensure_fence_sync_released(&sync_token_1, ReleaseCause::ExplicitClientRelease);
        assert_eq!(123, test_num_1.load(AtomicOrdering::SeqCst));
        assert_eq!(123, test_num_2.load(AtomicOrdering::SeqCst));
        assert_eq!(10, test_num_3.load(AtomicOrdering::SeqCst));
        assert!(manager.is_sync_token_released(&sync_token_1));
        assert!(manager.is_sync_token_released(&sync_token_2));
        assert!(!manager.is_sync_token_released(&sync_token_3));
        release_stream.end_processing();

        release_stream.begin_processing();
        manager.ensure_fence_sync_released(&sync_token_2, ReleaseCause::ExplicitClientRelease);
        assert_eq!(123, test_num_1.load(AtomicOrdering::SeqCst));
        assert_eq!(123, test_num_2.load(AtomicOrdering::SeqCst));
        assert_eq!(10, test_num_3.load(AtomicOrdering::SeqCst));
        assert!(manager.is_sync_token_released(&sync_token_1));
        assert!(manager.is_sync_token_released(&sync_token_2));
        assert!(!manager.is_sync_token_released(&sync_token_3));
        release_stream.end_processing();
    }
    param_test!(
        wait_with_out_of_order_sync_token_release,
        wait_with_out_of_order_sync_token_release_order_validation,
        wait_with_out_of_order_sync_token_release_graph_validation
    );

    fn wait_on_self_fails(graph: bool) {
        let manager = new_manager(graph);
        let release_buffer = CommandBufferId::from_unsafe_value(0x123);
        let wait_buffer = CommandBufferId::from_unsafe_value(0x234);
        let mut release_stream = SyncPointStream::new(&manager, GPU_IO, release_buffer);
        let mut wait_stream = SyncPointStream::new(&manager, GPU_IO, wait_buffer);
        release_stream.allocate_order_num();
        wait_stream.allocate_order_num();
        let sync_token = SyncToken::new(GPU_IO, wait_buffer, 1);

        wait_stream.begin_processing();
        let test_num = int_cell(10);
        let valid_wait = wait_stream.wait(&sync_token, set_integer(&test_num, 123));
        assert!(!valid_wait);
        assert_eq!(10, test_num.load(AtomicOrdering::SeqCst));
        assert!(!manager.is_sync_token_released(&sync_token));
    }
    param_test!(
        wait_on_self_fails,
        wait_on_self_fails_order_validation,
        wait_on_self_fails_graph_validation
    );

    fn release_after_wait_order_number(graph: bool) {
        let manager = new_manager(graph);
        let release_buffer = CommandBufferId::from_unsafe_value(0x123);
        let wait_buffer = CommandBufferId::from_unsafe_value(0x234);
        let mut release_stream = SyncPointStream::new(&manager, GPU_IO, release_buffer);
        let mut wait_stream = SyncPointStream::new(&manager, GPU_IO, wait_buffer);
        // Generate wait order number first.
        wait_stream.allocate_order_num();
        release_stream.allocate_order_num();
        let sync_token = SyncToken::new(GPU_IO, release_buffer, 1);

        wait_stream.begin_processing();
        let test_num = int_cell(10);
        let valid_wait = wait_stream.wait(&sync_token, set_integer(&test_num, 123));
        assert!(!valid_wait);
        assert_eq!(10, test_num.load(AtomicOrdering::SeqCst));
        assert!(!manager.is_sync_token_released(&sync_token));
    }
    #[test]
    fn release_after_wait_order_number_order_validation() {
        release_after_wait_order_number(false);
    }

    fn higher_order_number_release(graph: bool) {
        let manager = new_manager(graph);
        let release_buffer = CommandBufferId::from_unsafe_value(0x123);
        let wait_buffer = CommandBufferId::from_unsafe_value(0x234);
        let mut release_stream = SyncPointStream::new(&manager, GPU_IO, release_buffer);
        let mut wait_stream = SyncPointStream::new(&manager, GPU_IO, wait_buffer);
        // Generate wait order number first.
        wait_stream.allocate_order_num();
        release_stream.allocate_order_num();
        let sync_token = SyncToken::new(GPU_IO, release_buffer, 1);

        // Order number was higher but it was actually released.
        release_stream.begin_processing();
        manager.ensure_fence_sync_released(&sync_token, ReleaseCause::ExplicitClientRelease);
        release_stream.end_processing();

        // Release stream has already released so there's no need to wait.
        wait_stream.begin_processing();
        let test_num = int_cell(10);
        let valid_wait = wait_stream.wait(&sync_token, set_integer(&test_num, 123));
        assert!(!valid_wait);
        assert_eq!(10, test_num.load(AtomicOrdering::SeqCst));
        assert!(manager.is_sync_token_released(&sync_token));
    }
    param_test!(
        higher_order_number_release,
        higher_order_number_release_order_validation,
        higher_order_number_release_graph_validation
    );

    fn destroyed_client_release(graph: bool) {
        let manager = new_manager(graph);
        let release_buffer = CommandBufferId::from_unsafe_value(0x123);
        let wait_buffer = CommandBufferId::from_unsafe_value(0x234);
        let mut release_stream = SyncPointStream::new(&manager, GPU_IO, release_buffer);
        let mut wait_stream = SyncPointStream::new(&manager, GPU_IO, wait_buffer);
        release_stream.allocate_order_num();
        wait_stream.allocate_order_num();
        let sync_token = SyncToken::new(GPU_IO, release_buffer, 1);

        wait_stream.begin_processing();
        let test_num = int_cell(10);
        let valid_wait = wait_stream.wait(&sync_token, set_integer(&test_num, 123));
        assert!(valid_wait);
        assert_eq!(10, test_num.load(AtomicOrdering::SeqCst));

        // Destroying the client should release the wait.
        if let Some(client_state) = release_stream.client_state.take() {
            client_state.destroy();
        }
        assert_eq!(123, test_num.load(AtomicOrdering::SeqCst));
        assert!(manager.is_sync_token_released(&sync_token));
    }
    param_test!(
        destroyed_client_release,
        destroyed_client_release_order_validation,
        destroyed_client_release_graph_validation
    );

    #[test]
    fn non_existent_release_order_validation() {
        let manager = new_manager(false);
        let release_buffer = CommandBufferId::from_unsafe_value(0x123);
        let wait_buffer = CommandBufferId::from_unsafe_value(0x234);
        let mut release_stream = SyncPointStream::new(&manager, GPU_IO, release_buffer);
        let mut wait_stream = SyncPointStream::new(&manager, GPU_IO, wait_buffer);
        // Assign release stream order [1] and wait stream order [2]. A wait
        // stream of order [2] waiting on release stream of order [1] still
        // releases the fence sync even though nothing was released.
        release_stream.allocate_order_num();
        wait_stream.allocate_order_num();
        let sync_token = SyncToken::new(GPU_IO, release_buffer, 1);

        wait_stream.begin_processing();
        let test_num = int_cell(10);
        let valid_wait = wait_stream.wait(&sync_token, set_integer(&test_num, 123));
        assert!(valid_wait);
        assert_eq!(10, test_num.load(AtomicOrdering::SeqCst));
        assert!(!manager.is_sync_token_released(&sync_token));

        // No release but finishing the order number should automatically release.
        release_stream.begin_processing();
        assert_eq!(10, test_num.load(AtomicOrdering::SeqCst));
        release_stream.end_processing();
        assert_eq!(123, test_num.load(AtomicOrdering::SeqCst));
        assert!(!manager.is_sync_token_released(&sync_token));
    }

    #[test]
    fn non_existent_release2_order_validation() {
        let manager = new_manager(false);
        let release_buffer = CommandBufferId::from_unsafe_value(0x123);
        let wait_buffer = CommandBufferId::from_unsafe_value(0x234);
        let mut release_stream = SyncPointStream::new(&manager, GPU_IO, release_buffer);
        let mut wait_stream = SyncPointStream::new(&manager, GPU_IO, wait_buffer);
        // Release stream order [1], wait stream orders [2, 3]. The wait stream
        // [3] waits on release stream [1]; order [2] only exists on the wait
        // stream, so the release stream only knows about order [1].
        release_stream.allocate_order_num();
        wait_stream.allocate_order_num();
        wait_stream.allocate_order_num();
        let sync_token = SyncToken::new(GPU_IO, release_buffer, 1);
        assert!(!manager.is_sync_token_released(&sync_token));

        // Have wait with order [3] to wait on release.
        wait_stream.begin_processing();
        assert_eq!(2, wait_stream.order_data.current_order_num());
        wait_stream.end_processing();
        wait_stream.begin_processing();
        assert_eq!(3, wait_stream.order_data.current_order_num());
        let test_num = int_cell(10);
        let valid_wait = wait_stream.wait(&sync_token, set_integer(&test_num, 123));
        assert!(valid_wait);
        assert_eq!(10, test_num.load(AtomicOrdering::SeqCst));
        assert!(!manager.is_sync_token_released(&sync_token));

        // Even though release stream order [1] did not have a release, it
        // should have changed test_num although the fence sync is still not
        // released.
        release_stream.begin_processing();
        assert_eq!(1, release_stream.order_data.current_order_num());
        release_stream.end_processing();
        assert_eq!(123, test_num.load(AtomicOrdering::SeqCst));
        assert!(!manager.is_sync_token_released(&sync_token));

        // The wait callback does not get triggered again when it is released.
        test_num.store(1, AtomicOrdering::SeqCst);
        release_stream.allocate_order_num();
        release_stream.begin_processing();
        manager.ensure_fence_sync_released(&sync_token, ReleaseCause::ExplicitClientRelease);
        release_stream.end_processing();
        assert_eq!(1, test_num.load(AtomicOrdering::SeqCst));
        assert!(manager.is_sync_token_released(&sync_token));
    }

    #[test]
    fn non_existent_order_num_release_order_validation() {
        let manager = new_manager(false);
        let release_buffer = CommandBufferId::from_unsafe_value(0x123);
        let wait_buffer = CommandBufferId::from_unsafe_value(0x234);
        let mut release_stream = SyncPointStream::new(&manager, GPU_IO, release_buffer);
        let mut wait_stream = SyncPointStream::new(&manager, GPU_IO, wait_buffer);
        // Release stream orders [1, 4], wait stream orders [2, 3]. The wait
        // with order [3] waits on a fence sync in order [1] or [2]. Order [2]
        // does not exist on the release stream, so once the release stream
        // begins order [3] it releases the fence.
        release_stream.allocate_order_num();
        wait_stream.allocate_order_num();
        wait_stream.allocate_order_num();
        release_stream.allocate_order_num();
        let sync_token = SyncToken::new(GPU_IO, release_buffer, 1);

        wait_stream.begin_processing();
        assert_eq!(2, wait_stream.order_data.current_order_num());
        wait_stream.end_processing();
        wait_stream.begin_processing();
        assert_eq!(3, wait_stream.order_data.current_order_num());
        let test_num = int_cell(10);
        let valid_wait = wait_stream.wait(&sync_token, set_integer(&test_num, 123));
        assert!(valid_wait);
        assert_eq!(10, test_num.load(AtomicOrdering::SeqCst));

        // The release stream has no unprocessed order numbers less than 3, so
        // it runs the callback.
        release_stream.begin_processing();
        assert_eq!(1, release_stream.order_data.current_order_num());
        release_stream.end_processing();
        assert!(!manager.is_sync_token_released(&sync_token));
        assert_eq!(123, test_num.load(AtomicOrdering::SeqCst));

        // The wait callback does not get triggered again when it is released.
        release_stream.begin_processing();
        test_num.store(10, AtomicOrdering::SeqCst);
        manager.ensure_fence_sync_released(&sync_token, ReleaseCause::ExplicitClientRelease);
        assert_eq!(10, test_num.load(AtomicOrdering::SeqCst));
        assert!(manager.is_sync_token_released(&sync_token));
    }

    fn wait_on_same_sequence_fails(graph: bool) {
        let manager = new_manager(graph);
        let buffer_id = CommandBufferId::from_unsafe_value(0x123);
        let mut stream = SyncPointStream::new(&manager, GPU_IO, buffer_id);
        // Dummy order number to avoid the wait_order_num <= processed_order_num + 1
        // check in SyncPointOrderData::ValidateReleaseOrderNum.
        manager.generate_order_number();
        // Order number for the wait.
        stream.allocate_order_num();
        let sync_token = SyncToken::new(GPU_IO, buffer_id, 1);

        let test_num = int_cell(10);
        let valid_wait = manager.wait(
            &sync_token,
            stream.order_data.sequence_id(),
            stream.order_data.unprocessed_order_num(),
            set_integer(&test_num, 123),
        );
        assert!(!valid_wait);
        assert_eq!(10, test_num.load(AtomicOrdering::SeqCst));
        assert!(!manager.is_sync_token_released(&sync_token));
    }
    param_test!(
        wait_on_same_sequence_fails,
        wait_on_same_sequence_fails_order_validation,
        wait_on_same_sequence_fails_graph_validation
    );

    #[test]
    fn handle_invalid_wait_order_number_order_validation() {
        let manager = new_manager(false);
        let buffer_1 = CommandBufferId::from_unsafe_value(0x123);
        let buffer_2 = CommandBufferId::from_unsafe_value(0x234);
        let mut stream1 = SyncPointStream::new(&manager, GPU_IO, buffer_1);
        let mut stream2 = SyncPointStream::new(&manager, GPU_IO, buffer_2);
        stream1.allocate_order_num(); // stream 1, order num 1
        stream2.allocate_order_num(); // stream 2, order num 2
        stream2.allocate_order_num(); // stream 2, order num 3
        stream1.allocate_order_num(); // stream 1, order num 4

        // Run stream 1, order num 1.
        stream1.begin_processing();
        stream1.end_processing();

        // Stream 2 waits on stream 1 with order num 3. This wait is invalid
        // because there's no unprocessed order num less than 3 on stream 1.
        let test_num = int_cell(10);
        let valid_wait = manager.wait(
            &SyncToken::new(GPU_IO, buffer_1, 1),
            stream2.order_data.sequence_id(),
            3,
            set_integer(&test_num, 123),
        );
        assert!(!valid_wait);
        assert_eq!(10, test_num.load(AtomicOrdering::SeqCst));
    }

    #[test]
    fn retire_invalid_wait_after_order_number_passes_order_validation() {
        let manager = new_manager(false);
        let buffer_1 = CommandBufferId::from_unsafe_value(0x123);
        let buffer_2 = CommandBufferId::from_unsafe_value(0x234);
        let mut stream1 = SyncPointStream::new(&manager, GPU_IO, buffer_1);
        let mut stream2 = SyncPointStream::new(&manager, GPU_IO, buffer_2);
        stream1.allocate_order_num(); // stream 1, order num 1
        stream1.allocate_order_num(); // stream 1, order num 2
        stream2.allocate_order_num(); // stream 2, order num 3

        // Stream 2 waits on stream 1 with order num 3.
        let test_num = int_cell(10);
        let valid_wait = manager.wait(
            &SyncToken::new(GPU_IO, buffer_1, 1),
            stream2.order_data.sequence_id(),
            3,
            set_integer(&test_num, 123),
        );
        assert!(valid_wait);
        assert_eq!(10, test_num.load(AtomicOrdering::SeqCst));

        stream1.allocate_order_num(); // stream 1, order num 4

        // Run stream 1, order num 1. The wait isn't retired.
        stream1.begin_processing();
        stream1.end_processing();
        assert_eq!(10, test_num.load(AtomicOrdering::SeqCst));

        // Run stream 1, order num 2. The wait is retired because we reach the
        // last order number that was unprocessed when the wait was enqueued.
        stream1.begin_processing();
        stream1.end_processing();
        assert_eq!(123, test_num.load(AtomicOrdering::SeqCst));
    }

    #[test]
    fn handle_invalid_cyclic_waits_order_validation() {
        let manager = new_manager(false);
        let buffer_1 = CommandBufferId::from_unsafe_value(0x123);
        let buffer_2 = CommandBufferId::from_unsafe_value(0x234);
        let mut stream1 = SyncPointStream::new(&manager, GPU_IO, buffer_1);
        let mut stream2 = SyncPointStream::new(&manager, GPU_IO, buffer_2);
        stream1.allocate_order_num(); // stream 1, order num 1
        stream2.allocate_order_num(); // stream 2, order num 2
        stream1.allocate_order_num(); // stream 1, order num 3
        stream2.allocate_order_num(); // stream 2, order num 4

        // Stream 2 waits on stream 1 with order num 2.
        let test_num1 = int_cell(10);
        let valid_wait = manager.wait(
            &SyncToken::new(GPU_IO, buffer_1, 1),
            stream2.order_data.sequence_id(),
            2,
            set_integer(&test_num1, 123),
        );
        assert!(valid_wait);
        assert_eq!(10, test_num1.load(AtomicOrdering::SeqCst));

        // Stream 1 waits on stream 2 with order num 3.
        let test_num2 = int_cell(10);
        let valid_wait = manager.wait(
            &SyncToken::new(GPU_IO, buffer_2, 1),
            stream1.order_data.sequence_id(),
            3,
            set_integer(&test_num2, 123),
        );
        assert!(valid_wait);
        assert_eq!(10, test_num2.load(AtomicOrdering::SeqCst));

        // Run stream 1, order num 1. There is no unprocessed order num less
        // than 2 on stream 1, so the wait is released.
        stream1.begin_processing();
        stream1.end_processing();
        assert_eq!(123, test_num1.load(AtomicOrdering::SeqCst));
        assert_eq!(10, test_num2.load(AtomicOrdering::SeqCst));

        // Run stream 2, order num 2. There is no unprocessed order num less
        // than 3 on stream 2, so the wait is released.
        stream2.begin_processing();
        stream2.end_processing();
        assert_eq!(123, test_num1.load(AtomicOrdering::SeqCst));
        assert_eq!(123, test_num2.load(AtomicOrdering::SeqCst));
    }
}
