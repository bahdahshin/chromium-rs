// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The eviction of [`MemoryShard`] in the tests.
//!
//! This is `SqlPersistentStore::Backend::StartEviction`,
//! `SelectEvictionCandidates`, `EvictEntries`, `EvictEntriesHelper` and
//! `ResumePendingEviction` of `sql_persistent_store_backend.cc`, and the
//! `BackendShard` methods of `sql_persistent_store_backend_shard.cc` that call
//! them, on the rows of a [`MemoryDb`]. The index is the rows themselves: an
//! entry is in the in-memory index when it is live, which is when a row is not
//! doomed.
//!
//! The aggregator's callback must be `Send`, and the callbacks of the store are
//! not. So the work of each eviction is kept in a thread-local table, and the
//! callback that the aggregator gets only carries the key of its work. The
//! aggregator runs its callbacks on the thread of the caller through the
//! inline task runner of the fixture, so the work is always found.

use super::*;
use components_prefs_s1::performance_scenarios::{
    current_scenarios_match, default_idle_scenarios, InputScenario, LoadingScenario,
    ScenarioMemory, ScenarioScope,
};
use net_base_s3::features::{
    SIMPLE_CACHE_PRIORITIZED_CACHING, SIMPLE_CACHE_PRIORITIZED_CACHING_PRIORITIZATION_FACTOR,
    SIMPLE_CACHE_PRIORITIZED_CACHING_PRIORITIZATION_PERIOD,
    SQL_DISK_CACHE_CONSOLIDATED_IN_MEMORY_INDEX, SQL_DISK_CACHE_SIZE_AND_PRIORITY_AWARE_EVICTION,
};
use net_disk_cache_s1::memory_entry_data_hints::HINT_HIGH_PRIORITY;
use net_dns_s2::disk_cache::sql::eviction_candidate_aggregator::{
    EvictionCandidate as AggCandidate, EvictionTarget as AggTarget,
};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

/// The settings of the eviction that come from the features.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvictionSettings {
    /// `kSqlDiskCacheSizeAndPriorityAwareEviction`.
    pub size_and_priority_aware: bool,
    /// `kSqlDiskCacheConsolidatedInMemoryIndex`.
    pub consolidated_index: bool,
    /// `kSimpleCachePrioritizedCaching`.
    pub prioritized_caching: bool,
    /// `kSimpleCachePrioritizedCachingPrioritizationFactor`.
    pub prioritization_factor: i32,
    /// `kSimpleCachePrioritizedCachingPrioritizationPeriod`, in seconds.
    pub prioritization_period_secs: u64,
}

impl EvictionSettings {
    /// The settings that `features` gives, as the backend reads them.
    pub fn from_features(features: &FeatureList) -> Self {
        Self {
            size_and_priority_aware: SQL_DISK_CACHE_SIZE_AND_PRIORITY_AWARE_EVICTION.get(features),
            consolidated_index: SQL_DISK_CACHE_CONSOLIDATED_IN_MEMORY_INDEX.get(features),
            prioritized_caching: features.is_enabled(&SIMPLE_CACHE_PRIORITIZED_CACHING),
            prioritization_factor: SIMPLE_CACHE_PRIORITIZED_CACHING_PRIORITIZATION_FACTOR
                .get(features),
            prioritization_period_secs: u64::try_from(
                SIMPLE_CACHE_PRIORITIZED_CACHING_PRIORITIZATION_PERIOD
                    .get(features)
                    .in_secs(),
            )
            .unwrap_or(0),
        }
    }
}

thread_local! {
    /// The scenarios that the test sets: the global scope of the fixture's
    /// `PerformanceScenarioTestHelper`. The default is idle.
    static SCENARIOS: Cell<(LoadingScenario, InputScenario)> = const {
        Cell::new((LoadingScenario::NoPageLoading, InputScenario::NoInput))
    };
}

/// Sets the loading and input scenarios that [`browser_is_idle`] reads.
pub fn set_scenarios(loading: LoadingScenario, input: InputScenario) {
    SCENARIOS.with(|scenarios| scenarios.set((loading, input)));
}

/// The scenario memory of the fixture.
struct TestScenarios;

impl ScenarioMemory for TestScenarios {
    fn current_scenarios(&self, _scope: ScenarioScope) -> Option<(LoadingScenario, InputScenario)> {
        Some(SCENARIOS.with(|scenarios| scenarios.get()))
    }
}

/// `IsBrowserIdle()`: whether the current scenarios match the idle pattern.
pub fn browser_is_idle() -> bool {
    current_scenarios_match(
        &TestScenarios,
        ScenarioScope::Global,
        default_idle_scenarios(),
    )
}

/// `CalculateSortValue()`: the value that the candidates are sorted by. Larger
/// values are evicted first.
pub fn calculate_sort_value(
    time_since_last_used: u64,
    bytes_usage: u64,
    is_high_priority: bool,
    prioritized_caching_enabled: bool,
    caching_prioritization_period_in_seconds: u64,
    caching_prioritization_factor: i32,
) -> u64 {
    let static_size = u64::try_from(SQL_BACKEND_STATIC_RESOURCE_SIZE).unwrap_or(0);
    let mut sort_value =
        time_since_last_used.saturating_mul(bytes_usage.saturating_add(static_size));
    if prioritized_caching_enabled
        && time_since_last_used < caching_prioritization_period_in_seconds
        && is_high_priority
    {
        // The divisor is an `int` in C++, converted to `uint64_t`.
        sort_value /= caching_prioritization_factor as u64;
    }
    sort_value
}

/// `SortAndFilterCandidates()`: sorts the candidates by sort value, largest
/// first, and keeps only the ones that free `size_to_be_removed` bytes.
fn sort_and_filter_candidates(
    candidates: &mut Vec<AggCandidate<ResId, EvictionShardId>>,
    size_to_be_removed: i64,
) {
    candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.sort_value));
    let mut total: i64 = 0;
    let mut keep = 0;
    while keep < candidates.len() && size_to_be_removed > total {
        total = total.saturating_add(candidates[keep].entry_size_with_overhead);
        keep += 1;
    }
    candidates.truncate(keep);
}

/// The flags of a shard that its eviction and its index calls read.
#[derive(Default)]
pub struct ShardFlags {
    /// Set when `Initialize` succeeds.
    pub initialized: Cell<bool>,
    /// Set by `RazeAndPoisonForTesting`: the database is closed.
    pub closed: Cell<bool>,
    /// Set by `LoadInMemoryIndex`. Until then the index is not ready.
    pub index_loaded: Cell<bool>,
}

/// The state that an eviction of one shard needs, and that outlives the call
/// that starts it, since the work runs when the shard gets to it.
pub struct EvictionState {
    db: MemoryDbHandle,
    pending: Rc<RefCell<PendingCallbacks>>,
    flags: Rc<ShardFlags>,
    shard_id: ShardId,
    clock: Arc<SharedClock>,
    settings: EvictionSettings,
    /// `pending_eviction_targets_`: the targets that an eviction did not reach.
    pending_targets: RefCell<EvictionTargetQueue>,
    /// `SetEvictionHookForTesting`: runs before each target is deleted.
    pub(super) hook: RefCell<Option<Rc<dyn Fn()>>>,
    /// `index_` is moved to a running eviction: the index is not visible until
    /// the eviction calls back.
    pub(super) in_flight: Cell<bool>,
    /// The hints that `SetInMemoryEntryDataHints` gave, by resource ID. They
    /// replace the hints of the row in the in-memory index. A write of new
    /// hints removes its entry, as the write also sets the index.
    pub(super) index_overrides: RefCell<BTreeMap<ResId, u8>>,
}

impl EvictionState {
    pub fn new(
        db: MemoryDbHandle,
        pending: Rc<RefCell<PendingCallbacks>>,
        flags: Rc<ShardFlags>,
        shard_id: ShardId,
        clock: Arc<SharedClock>,
        settings: EvictionSettings,
    ) -> Self {
        Self {
            db,
            pending,
            flags,
            shard_id,
            clock,
            settings,
            pending_targets: RefCell::new(VecDeque::new()),
            hook: RefCell::new(None),
            in_flight: Cell::new(false),
            index_overrides: RefCell::new(BTreeMap::new()),
        }
    }

    /// Runs `run` now, or queues it while the shard defers its callbacks and
    /// work.
    pub(super) fn deliver(&self, run: impl FnOnce() + 'static) {
        let defer = self.pending.borrow().defer;
        if defer {
            self.pending.borrow_mut().queue.push_back(Box::new(run));
        } else {
            run();
        }
    }

    /// `CheckDatabaseStatus()`: the simulated failure first, then
    /// `kNotInitialized` before `Initialize` has succeeded.
    pub(super) fn check_status(&self) -> Result<(), Error> {
        if self.db.borrow().simulate_failure {
            return Err(Error::FailedForTesting);
        }
        if !self.flags.initialized.get() {
            return Err(Error::NotInitialized);
        }
        if self.flags.closed.get() {
            return Err(Error::DatabaseClosed);
        }
        Ok(())
    }

    /// The hints of the entry `res_id` in the in-memory index: the value that
    /// `SetInMemoryEntryDataHints` gave, or the hints of the row.
    pub(super) fn index_hints(&self, res_id: ResId, row_hints: u8) -> u8 {
        self.index_overrides
            .borrow()
            .get(&res_id)
            .copied()
            .unwrap_or(row_hints)
    }

    /// `SelectEvictionCandidates`. `status` is `CheckDatabaseStatus()`, and
    /// `index_loaded` says whether the in-memory index exists, which the
    /// priority of the entries needs.
    fn select_candidates(
        &self,
        status: Result<(), Error>,
        size_to_be_removed: i64,
        excluded: &BTreeSet<ResId>,
        is_idle_time_eviction: bool,
        index_loaded: bool,
    ) -> Result<Vec<AggCandidate<ResId, EvictionShardId>>, Error> {
        if is_idle_time_eviction && !browser_is_idle() {
            return Err(Error::Aborted);
        }
        status?;
        let settings = self.settings;
        let now = self.clock.time_now();
        let high_priority: BTreeSet<ResId> = if index_loaded && settings.size_and_priority_aware {
            self.db
                .borrow()
                .rows
                .iter()
                .filter(|row| {
                    !row.doomed && self.index_hints(row.res_id, row.hints) & HINT_HIGH_PRIORITY != 0
                })
                .map(|row| row.res_id)
                .collect()
        } else {
            BTreeSet::new()
        };
        // `ORDER BY last_used`: the rows are in the order of their IDs, and
        // the sort is stable, so equal times keep that order.
        let mut live: Vec<(ResId, i64, Time)> = self
            .db
            .borrow()
            .rows
            .iter()
            .filter(|row| !row.doomed)
            .map(|row| (row.res_id, row.bytes_usage(), row.last_used))
            .collect();
        live.sort_by_key(|entry| entry.2);
        let mut candidates = Vec::new();
        let mut total: i64 = 0;
        for (res_id, bytes_usage, last_used) in live {
            if is_idle_time_eviction && !browser_is_idle() {
                return Err(Error::Aborted);
            }
            if excluded.contains(&res_id) {
                continue;
            }
            // `(now - last_used).InSeconds()` is an `int64_t` that is read as
            // `uint64_t`.
            let time_since_last_used = (now - last_used).in_secs() as u64;
            let static_size = i64::from(SQL_BACKEND_STATIC_RESOURCE_SIZE);
            let sort_value = if settings.size_and_priority_aware {
                calculate_sort_value(
                    time_since_last_used,
                    bytes_usage as u64,
                    high_priority.contains(&res_id),
                    settings.prioritized_caching,
                    settings.prioritization_period_secs,
                    settings.prioritization_factor,
                )
            } else {
                time_since_last_used
            };
            candidates.push(AggCandidate {
                res_id,
                shard_id: EvictionShardId(self.shard_id),
                entry_size_with_overhead: bytes_usage.saturating_add(static_size),
                sort_value: i64::try_from(sort_value).unwrap_or(i64::MAX),
            });
            if !settings.size_and_priority_aware {
                total = total
                    .saturating_add(bytes_usage)
                    .saturating_add(static_size);
                if size_to_be_removed <= total {
                    // For LRU eviction that is not size and priority aware, the
                    // rows are read in order, so there is no need to read more.
                    return Ok(candidates);
                }
            }
        }
        if !settings.size_and_priority_aware {
            return Ok(candidates);
        }
        sort_and_filter_candidates(&mut candidates, size_to_be_removed);
        Ok(candidates)
    }

    /// `EvictEntriesHelper`: deletes the targets in order, until the abort flag
    /// is set and the mandatory size is reached, or the browser is no longer
    /// idle. A target that is not in the table is skipped when
    /// `trust_target_size` is false. Returns the error and the number of
    /// evicted entries. The targets that were not reached stay in `queue`.
    #[allow(clippy::too_many_arguments)]
    fn evict_entries_helper(
        &self,
        status: Result<(), Error>,
        queue: &mut EvictionTargetQueue,
        excluded: &BTreeSet<ResId>,
        is_idle_time_eviction: bool,
        abort: &AtomicBool,
        remaining_mandatory_size: &AtomicI64,
        trust_target_size: bool,
    ) -> (Result<(), Error>, usize) {
        if let Err(error) = status {
            return (Err(error), 0);
        }
        let static_size = i64::from(SQL_BACKEND_STATIC_RESOURCE_SIZE);
        let mut evicted = 0;
        while let Some(target) = queue.front().copied() {
            if (is_idle_time_eviction && !browser_is_idle())
                || (abort.load(Ordering::Relaxed)
                    && remaining_mandatory_size.load(Ordering::Relaxed) <= 0)
            {
                break;
            }
            queue.pop_front();
            if excluded.contains(&target.res_id) {
                continue;
            }
            let hook = self.hook.borrow().clone();
            if let Some(hook) = hook {
                hook();
            }
            let deleted_byte = {
                let mut db = self.db.borrow_mut();
                if trust_target_size {
                    let Some(index) = db.index_of(target.res_id) else {
                        return (Err(Error::NotFound), evicted);
                    };
                    db.rows.remove(index);
                    target.entry_size_with_overhead - static_size
                } else {
                    // Only a live entry is deleted. A target that is gone is
                    // ignored, and eviction goes on.
                    let Some(index) = db
                        .rows
                        .iter()
                        .position(|row| row.res_id == target.res_id && !row.doomed)
                    else {
                        continue;
                    };
                    let bytes_usage = db.rows[index].bytes_usage();
                    db.rows.remove(index);
                    bytes_usage
                }
            };
            remaining_mandatory_size
                .fetch_sub(deleted_byte.saturating_add(static_size), Ordering::Relaxed);
            evicted += 1;
        }
        (Ok(()), evicted)
    }
}

/// The work that the aggregator's callback runs on the shard.
type AggregatorJob = Box<dyn FnOnce(VecDeque<AggTarget<ResId>>, TimeTicks)>;

thread_local! {
    static AGGREGATOR_JOBS: RefCell<BTreeMap<u64, AggregatorJob>> =
        const { RefCell::new(BTreeMap::new()) };
    static NEXT_AGGREGATOR_JOB: Cell<u64> = const { Cell::new(0) };
}

/// Keeps `job` until the aggregator calls back with its key.
fn register_aggregator_job(job: AggregatorJob) -> u64 {
    let id = NEXT_AGGREGATOR_JOB.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    });
    AGGREGATOR_JOBS.with(|jobs| jobs.borrow_mut().insert(id, job));
    id
}

/// Runs the job of `id` with the targets that the aggregator selected.
fn run_aggregator_job(id: u64, targets: VecDeque<AggTarget<ResId>>, now: TimeTicks) {
    let job = AGGREGATOR_JOBS.with(|jobs| jobs.borrow_mut().remove(&id));
    match job {
        Some(job) => job(targets, now),
        None => panic!("the aggregator called back for a job that is not waiting"),
    }
}

impl MemoryShard {
    /// `BackendShard::StartEviction`. The work runs when the shard gets to it:
    /// it selects the candidates, gives them to the aggregator, and deletes the
    /// targets that the aggregator selects. The callback runs once, with the
    /// result, and the index is visible again.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn start_eviction_impl(
        &self,
        size_to_be_removed: i64,
        excluded: BTreeSet<ResId>,
        is_idle_time_eviction: bool,
        aggregator: Arc<EvictionCandidateAggregator<ResId, EvictionShardId>>,
        eviction_abort_flag: Arc<AtomicBool>,
        remaining_mandatory_size: Arc<AtomicI64>,
        callback: RepeatingCallback<EvictionResult>,
    ) {
        let state = self.eviction.clone();
        state.in_flight.set(true);
        let work_state = state.clone();
        state.deliver(move || {
            let state = work_state;
            let index_loaded = state.flags.index_loaded.get();
            // An error in the selection is not reported: the candidates are
            // empty, and the status is checked again when the targets are
            // evicted.
            let candidates = state
                .select_candidates(
                    state.check_status(),
                    size_to_be_removed,
                    &excluded,
                    is_idle_time_eviction,
                    index_loaded,
                )
                .unwrap_or_default();
            let trust_target_size = !(index_loaded && state.settings.consolidated_index);
            let job_state = state.clone();
            let job: AggregatorJob = Box::new(move |targets, _now| {
                let mut queue: EvictionTargetQueue = targets
                    .into_iter()
                    .map(|target| {
                        EvictionTarget::new(target.res_id, target.entry_size_with_overhead)
                    })
                    .collect();
                let (result, evicted) = job_state.evict_entries_helper(
                    job_state.check_status(),
                    &mut queue,
                    &BTreeSet::new(),
                    is_idle_time_eviction,
                    &eviction_abort_flag,
                    &remaining_mandatory_size,
                    trust_target_size,
                );
                *job_state.pending_targets.borrow_mut() = queue;
                let error = result.err().unwrap_or(Error::Ok);
                let finish_state = job_state.clone();
                job_state.deliver(move || {
                    finish_state.in_flight.set(false);
                    callback(EvictionResult::new(error, evicted, Vec::new()));
                });
            });
            let id = register_aggregator_job(job);
            aggregator.on_candidate(
                EvictionShardId(state.shard_id),
                candidates,
                Box::new(move |targets, now| run_aggregator_job(id, targets, now)),
            );
        });
    }

    /// `BackendShard::ResumePendingEviction`: deletes the pending targets. The
    /// callback runs at once when there are none.
    pub(super) fn resume_pending_eviction_impl(
        &self,
        excluded: BTreeSet<ResId>,
        is_idle_time_eviction: bool,
        eviction_abort_flag: Arc<AtomicBool>,
        remaining_mandatory_size: Arc<AtomicI64>,
        callback: RepeatingCallback<EvictionResult>,
    ) {
        if self.eviction.pending_targets.borrow().is_empty() {
            callback(EvictionResult::new(Error::Ok, 0, Vec::new()));
            return;
        }
        let state = self.eviction.clone();
        state.in_flight.set(true);
        let work_state = state.clone();
        state.deliver(move || {
            let state = work_state;
            let mut queue = std::mem::take(&mut *state.pending_targets.borrow_mut());
            let (result, evicted) = state.evict_entries_helper(
                state.check_status(),
                &mut queue,
                &excluded,
                is_idle_time_eviction,
                &eviction_abort_flag,
                &remaining_mandatory_size,
                false,
            );
            *state.pending_targets.borrow_mut() = queue;
            let error = result.err().unwrap_or(Error::Ok);
            let finish_state = state.clone();
            state.deliver(move || {
                finish_state.in_flight.set(false);
                callback(EvictionResult::new(error, evicted, Vec::new()));
            });
        });
    }

    /// `BackendShard::HasPendingEviction`.
    pub(super) fn has_pending_eviction_impl(&self) -> bool {
        !self.eviction.pending_targets.borrow().is_empty()
    }
}
