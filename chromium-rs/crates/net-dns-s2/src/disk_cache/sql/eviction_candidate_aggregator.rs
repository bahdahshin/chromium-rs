// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/eviction_candidate_aggregator.{h,cc}`.
//!
//! `SqlPersistentStore` is not ported. The aggregator takes its types as
//! type parameters: `R` for `SqlPersistentStore::ResId` and `S` for
//! `SqlPersistentStore::ShardId`. The shard ID is an index into the vector of
//! task runners, through [`ShardId::value`].

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use chromium_base::time::{Clock, TimeTicks};

/// `SqlPersistentStore::ShardId`: the index of a shard, from `value()`.
pub trait ShardId: Copy + Send + 'static {
    /// `ShardId::value()`: the index of the shard, in `0..num_shards`.
    fn value(self) -> usize;
}

/// The task runner of a shard, `base::SequencedTaskRunner`. The aggregator
/// posts tasks from any thread, so the tasks must be `Send`.
pub trait ShardTaskRunner: Send + Sync {
    /// `RunsTasksInCurrentSequence()`.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// `PostTask`. The task runs later, on the sequence of the runner.
    fn post_task(&self, task: Box<dyn FnOnce() + Send>);
}

/// `SqlPersistentStore::EvictionTarget`: an entry to evict and its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvictionTarget<R> {
    pub res_id: R,
    pub entry_size_with_overhead: i64,
}

/// `SqlPersistentStore::EvictionTargetQueue`: the entries to evict on one
/// shard, in order.
pub type EvictionTargetQueue<R> = VecDeque<EvictionTarget<R>>;

/// `EvictionCandidateAggregator::EvictionCandidate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvictionCandidate<R, S> {
    pub res_id: R,
    pub shard_id: S,
    /// The size of the entry in bytes, including the static overhead.
    pub entry_size_with_overhead: i64,
    pub sort_value: i64,
}

/// `EvictionCandidateSelectedCallback`: runs on the shard with the targets it
/// must evict and the time they were selected.
pub type EvictionCandidateSelectedCallback<R> =
    Box<dyn FnOnce(EvictionTargetQueue<R>, TimeTicks) + Send>;

/// The candidates and callbacks of all shards, once all have reported.
type AddedCandidates<R, S> = (
    Vec<Vec<EvictionCandidate<R, S>>>,
    Vec<Option<EvictionCandidateSelectedCallback<R>>>,
);

struct State<R, S> {
    /// A list of eviction candidates from each shard. Not ordered by shard ID,
    /// but in the order that `on_candidate` was called.
    candidates_per_shard: Vec<Vec<EvictionCandidate<R, S>>>,
    /// Callbacks to run on each shard after the candidates are selected. Indexed
    /// by shard ID.
    selected_callbacks: Vec<Option<EvictionCandidateSelectedCallback<R>>>,
}

/// `EvictionCandidateAggregator`: collects the eviction candidates of several
/// shards, sorts them by last-used time, and selects the entries to evict.
pub struct EvictionCandidateAggregator<R, S> {
    /// The total size of entries to be removed.
    size_to_be_removed: i64,
    /// The task runners of the shards, used to post back the eviction tasks.
    task_runners: Vec<Arc<dyn ShardTaskRunner>>,
    /// The clock for `base::TimeTicks::Now()`.
    clock: Arc<dyn Clock + Send + Sync>,
    /// Protects the candidates and callbacks of the shards that have reported.
    state: Mutex<State<R, S>>,
}

impl<R: Copy + Send + 'static, S: ShardId> EvictionCandidateAggregator<R, S> {
    /// `EvictionCandidateAggregator(size_to_be_removed, task_runners)`.
    ///
    /// `clock` stands in for `base::TimeTicks::Now()`.
    pub fn new(
        size_to_be_removed: i64,
        task_runners: Vec<Arc<dyn ShardTaskRunner>>,
        clock: Arc<dyn Clock + Send + Sync>,
    ) -> Self {
        let num_shards = task_runners.len();
        Self {
            size_to_be_removed,
            task_runners,
            clock,
            state: Mutex::new(State {
                candidates_per_shard: Vec::with_capacity(num_shards),
                selected_callbacks: (0..num_shards).map(|_| None).collect(),
            }),
        }
    }

    /// `OnCandidate`: called by each shard with its candidates, on the task
    /// runner of the shard. Once all shards have reported, the candidates are
    /// aggregated and each shard's callback runs on its task runner. The
    /// callback of the last reporting shard runs synchronously in this call,
    /// and the others are posted as tasks.
    ///
    /// # Panics
    ///
    /// Panics if `shard_id` is not an index of a task runner, or if the call is
    /// not made on the task runner of the shard (`CHECK` in C++).
    pub fn on_candidate(
        &self,
        shard_id: S,
        candidate: Vec<EvictionCandidate<R, S>>,
        selected_callback: EvictionCandidateSelectedCallback<R>,
    ) {
        let runner = self.task_runners.get(shard_id.value());
        assert!(
            runner.is_some_and(|r| r.runs_tasks_in_current_sequence()),
            "OnCandidate must run on the task runner of its shard"
        );
        let Some((candidates_per_shard, selected_callbacks)) =
            self.add_candidates(shard_id, candidate, selected_callback)
        else {
            return;
        };
        self.aggregate_candidates_and_run_callbacks(
            candidates_per_shard,
            selected_callbacks,
            shard_id,
        );
    }

    /// `AddCandidates`: adds the candidates of one shard. Once all shards have
    /// reported, returns the candidates and callbacks of all of them.
    fn add_candidates(
        &self,
        shard_id: S,
        new_candidates: Vec<EvictionCandidate<R, S>>,
        new_selected_callback: EvictionCandidateSelectedCallback<R>,
    ) -> Option<AddedCandidates<R, S>> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.candidates_per_shard.push(new_candidates);
        if let Some(slot) = state.selected_callbacks.get_mut(shard_id.value()) {
            *slot = Some(new_selected_callback);
        }
        if state.candidates_per_shard.len() != self.get_size_of_shards() {
            return None;
        }
        let candidates_per_shard = std::mem::take(&mut state.candidates_per_shard);
        let selected_callbacks = std::mem::take(&mut state.selected_callbacks);
        Some((candidates_per_shard, selected_callbacks))
    }

    /// `AggregateCandidatesAndRunCallbacks`: sorts the candidates by sort value
    /// and selects the entries to evict. Then it runs each shard's callback on
    /// the task runner of the shard. The last shard's callback runs here.
    fn aggregate_candidates_and_run_callbacks(
        &self,
        candidates_per_shard: Vec<Vec<EvictionCandidate<R, S>>>,
        selected_callbacks: Vec<Option<EvictionCandidateSelectedCallback<R>>>,
        last_shard_id: S,
    ) {
        let mut all_candidates: Vec<EvictionCandidate<R, S>> =
            candidates_per_shard.into_iter().flatten().collect();
        // Sort candidates by sort_value, largest first. std::sort does not keep
        // ties in order, so the order of ties here can differ from C++.
        all_candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.sort_value));

        let num_shards = self.get_size_of_shards();
        let mut eviction_targets_per_shard: Vec<EvictionTargetQueue<R>> =
            (0..num_shards).map(|_| VecDeque::new()).collect();
        let mut removed_total_size: i64 = 0;
        for candidate in &all_candidates {
            if removed_total_size >= self.size_to_be_removed {
                break;
            }
            removed_total_size =
                removed_total_size.saturating_add(candidate.entry_size_with_overhead);
            if let Some(queue) = eviction_targets_per_shard.get_mut(candidate.shard_id.value()) {
                queue.push_back(EvictionTarget {
                    res_id: candidate.res_id,
                    entry_size_with_overhead: candidate.entry_size_with_overhead,
                });
            }
        }

        let mut selected_callbacks = selected_callbacks;
        let mut targets = eviction_targets_per_shard.into_iter();
        let mut last_callback = None;
        for (i, slot) in selected_callbacks.iter_mut().enumerate() {
            let queue = targets.next().unwrap_or_default();
            let Some(callback) = slot.take() else {
                continue;
            };
            if i == last_shard_id.value() {
                // The last shard's callback runs on the current thread, so it
                // is not posted.
                last_callback = Some((callback, queue));
                continue;
            }
            // The task runner of the shard. Its index is valid, as the
            // callbacks come from the shards.
            if let Some(runner) = self.task_runners.get(i) {
                // `base::TimeTicks::Now()` is evaluated when the task is posted.
                let post_task_time = self.clock.now_ticks();
                runner.post_task(Box::new(move || callback(queue, post_task_time)));
            }
        }
        // Run the last shard's callback on the current thread, to avoid an
        // unnecessary thread hop.
        if let Some((callback, queue)) = last_callback {
            callback(queue, self.clock.now_ticks());
        }
    }

    /// `GetSizeOfShards`.
    fn get_size_of_shards(&self) -> usize {
        self.task_runners.len()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::sync::Mutex;
    use std::thread::{self, ThreadId};
    use std::time::Duration;

    use chromium_base::time::{Clock, Time, TimeTicks};

    use super::*;

    /// A `ResId` for the tests.
    type TestResId = i64;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct TestShardId(usize);

    impl ShardId for TestShardId {
        fn value(self) -> usize {
            self.0
        }
    }

    /// A clock for the tests. Its times are not checked.
    struct TestClockSendSync;

    impl Clock for TestClockSendSync {
        fn now(&self) -> Time {
            Time::default()
        }

        fn now_ticks(&self) -> TimeTicks {
            TimeTicks::default()
        }
    }

    /// A sequence of tasks on its own thread, as `ThreadPool`'s sequenced task
    /// runners are.
    struct ThreadRunner {
        sender: Mutex<mpsc::Sender<Box<dyn FnOnce() + Send>>>,
        thread_id: ThreadId,
    }

    impl ThreadRunner {
        fn new() -> Self {
            let (sender, receiver) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
            let handle = thread::spawn(move || {
                for task in receiver {
                    task();
                }
            });
            let thread_id = handle.thread().id();
            // The thread ends when the sender is dropped.
            drop(handle);
            Self {
                sender: Mutex::new(sender),
                thread_id,
            }
        }
    }

    impl ShardTaskRunner for ThreadRunner {
        fn runs_tasks_in_current_sequence(&self) -> bool {
            thread::current().id() == self.thread_id
        }

        fn post_task(&self, task: Box<dyn FnOnce() + Send>) {
            if let Ok(sender) = self.sender.lock() {
                let _ = sender.send(task);
            }
        }
    }

    fn runners(count: usize) -> Vec<Arc<dyn ShardTaskRunner>> {
        (0..count)
            .map(|_| Arc::new(ThreadRunner::new()) as Arc<dyn ShardTaskRunner>)
            .collect()
    }

    fn candidate(
        res_id: TestResId,
        shard: usize,
        size: i64,
        sort_value: i64,
    ) -> EvictionCandidate<TestResId, TestShardId> {
        EvictionCandidate {
            res_id,
            shard_id: TestShardId(shard),
            entry_size_with_overhead: size,
            sort_value,
        }
    }

    fn target(res_id: TestResId, size: i64) -> EvictionTarget<TestResId> {
        EvictionTarget {
            res_id,
            entry_size_with_overhead: size,
        }
    }

    /// Runs `on_candidate` for each shard on its runner, and returns the
    /// eviction targets that each shard's callback gets, in shard order.
    fn run_aggregation(
        size_to_be_removed: i64,
        task_runners: Vec<Arc<dyn ShardTaskRunner>>,
        shard_candidates: Vec<Vec<EvictionCandidate<TestResId, TestShardId>>>,
    ) -> Vec<Vec<EvictionTarget<TestResId>>> {
        let num_shards = task_runners.len();
        let aggregator = Arc::new(EvictionCandidateAggregator::new(
            size_to_be_removed,
            task_runners.clone(),
            Arc::new(TestClockSendSync),
        ));
        let (results_sender, results) =
            mpsc::channel::<(usize, bool, Vec<EvictionTarget<TestResId>>)>();
        for (shard, candidates) in shard_candidates.into_iter().enumerate() {
            let aggregator = Arc::clone(&aggregator);
            let results_sender = results_sender.clone();
            let runner = Arc::clone(&task_runners[shard]);
            let callback: EvictionCandidateSelectedCallback<TestResId> =
                Box::new(move |queue, _post_task_time| {
                    // The callback must run on the task runner of its shard.
                    let on_own_runner = runner.runs_tasks_in_current_sequence();
                    let targets: Vec<EvictionTarget<TestResId>> = queue.into_iter().collect();
                    let _ = results_sender.send((shard, on_own_runner, targets));
                });
            task_runners[shard].post_task(Box::new(move || {
                aggregator.on_candidate(TestShardId(shard), candidates, callback);
            }));
        }
        let mut per_shard = vec![Vec::new(); num_shards];
        for _ in 0..num_shards {
            let (shard, on_own_runner, targets) = results
                .recv_timeout(Duration::from_secs(10))
                .expect("every shard gets its callback");
            assert!(
                on_own_runner,
                "shard {shard}'s callback is not on its runner"
            );
            per_shard[shard] = targets;
        }
        per_shard
    }

    #[test]
    fn sorts_by_sort_value() {
        // Remove 100 bytes: the two entries with the highest sort values are
        // selected, one from each shard.
        let shards = run_aggregation(
            100,
            runners(2),
            vec![
                vec![candidate(1, 0, 50, 100), candidate(2, 0, 50, 70)],
                vec![candidate(3, 1, 60, 90), candidate(4, 1, 60, 80)],
            ],
        );
        assert_eq!(shards[0], vec![target(1, 50)]);
        assert_eq!(shards[1], vec![target(3, 60)]);
    }

    #[test]
    fn selects_enough_to_remove() {
        // Remove 100 bytes. The two highest sort values sum to 90 (40 + 50), so
        // the third (50 bytes) is also selected, bringing the total to 140.
        let shards = run_aggregation(
            100,
            runners(1),
            vec![vec![
                candidate(1, 0, 40, 100),
                candidate(2, 0, 50, 90),
                candidate(3, 0, 50, 80),
                candidate(4, 0, 80, 70),
            ]],
        );
        assert_eq!(shards[0], vec![target(1, 40), target(2, 50), target(3, 50)]);
    }

    #[test]
    fn handles_multiple_sequences() {
        let shards = run_aggregation(
            150,
            runners(3),
            vec![
                vec![candidate(1, 0, 50, 100), candidate(2, 0, 50, 50)],
                vec![candidate(3, 1, 60, 90)],
                vec![candidate(4, 2, 70, 80), candidate(5, 2, 10, 70)],
            ],
        );
        assert_eq!(shards[0], vec![target(1, 50)]);
        assert_eq!(shards[1], vec![target(3, 60)]);
        assert_eq!(shards[2], vec![target(4, 70)]);
    }
}
