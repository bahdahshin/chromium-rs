// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/process_snapshot/process_snapshot_server.{h,cc}`.
//!
//! The C++ server takes the process snapshot on a thread-pool sequence, and it
//! refreshes the snapshot with a `base::RepeatingTimer`. The crate has no sequenced
//! runner or repeating timer. So the snapshot is the [`ProcessSnapshotSource`]
//! trait, the timer is the [`RepeatingTimer`] trait, and the caller drives the timer
//! by calling [`ProcessSnapshotServer::on_timer_fired`]. The snapshot is taken on
//! the calling thread, not on a sequence, so the posted reply of the C++ code is a
//! direct call here.
//!
//! The C++ process-wide singleton is [`get_process_snapshot_server`]: one server per
//! thread, with the `/proc` snapshot [`ProcFsSnapshot`] and the [`ManualTimer`].
//!
//! The C++ `base::TimeDelta::Max()` is [`Duration::MAX`].

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// The source of the process snapshot. It stands for `base::ProcessIterator`
/// with `Snapshot()`, which the C++ `GetProcessSnapshot` runs.
pub trait ProcessSnapshotSource {
    /// One entry of the snapshot, which is `base::ProcessEntry` in C++.
    type Entry;

    /// Takes the process snapshot.
    fn snapshot(&mut self) -> Vec<Self::Entry>;
}

/// The timer that refreshes the snapshot. It stands for `base::RepeatingTimer`.
pub trait RepeatingTimer {
    /// `IsRunning`.
    fn is_running(&self) -> bool;

    /// `GetCurrentDelay`, the delay of the running timer.
    fn current_delay(&self) -> Duration;

    /// `Start`, with the new delay. The timer repeats until it is stopped.
    fn start(&mut self, delay: Duration);

    /// `Stop`.
    fn stop(&mut self);
}

/// `ProcessSnapshotServer::Observer`: the desired refresh time, which the observer
/// passes to its constructor. The observer embeds it, as the C++ base class does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ObserverDelay {
    desired_refresh_time: Duration,
}

impl ObserverDelay {
    /// `Observer(base::TimeDelta desired_refresh_time)`.
    pub fn new(desired_refresh_time: Duration) -> Self {
        Self {
            desired_refresh_time,
        }
    }

    /// `desired_refresh_time()`.
    pub fn desired_refresh_time(&self) -> Duration {
        self.desired_refresh_time
    }
}

/// `ProcessSnapshotServer::Observer`. The observer is shared, since the server
/// and the caller both hold it, as the C++ code holds a raw pointer.
pub trait ProcessSnapshotObserver<E> {
    /// `desired_refresh_time`: the time between two successive refreshes that the
    /// observer wants. The server uses the smallest of them.
    fn desired_refresh_time(&self) -> Duration;

    /// `OnProcessSnapshotRefreshed`. It may be called with intervals shorter than
    /// the desired refresh time, because other observers want higher rates.
    fn on_process_snapshot_refreshed(&mut self, snapshot: &[E]);
}

/// A shared observer handle.
pub type ProcessSnapshotObserverHandle<E> = Rc<RefCell<dyn ProcessSnapshotObserver<E>>>;

/// `ProcessSnapshotServer`.
pub struct ProcessSnapshotServer<S: ProcessSnapshotSource, T: RepeatingTimer> {
    source: S,
    /// The cached snapshot. It is only valid while the timer is running.
    snapshot: Vec<S::Entry>,
    timer: T,
    observers: Vec<ProcessSnapshotObserverHandle<S::Entry>>,
}

impl<S: ProcessSnapshotSource, T: RepeatingTimer> ProcessSnapshotServer<S, T> {
    /// Makes a server that takes its snapshots from `source` and refreshes them
    /// with `timer`.
    pub fn new(source: S, timer: T) -> Self {
        Self {
            source,
            snapshot: Vec::new(),
            timer,
            observers: Vec::new(),
        }
    }

    /// `snapshot()`: the current cached snapshot.
    pub fn snapshot(&self) -> &[S::Entry] {
        &self.snapshot
    }

    /// `GetTimerForTesting`.
    pub fn timer_for_testing(&self) -> &T {
        &self.timer
    }

    /// `AddObserver`. If the observer has a lower desired refresh time than all the
    /// current observers, the refresh rate is changed to match it. The first
    /// observer triggers an immediate refresh.
    pub fn add_observer(&mut self, observer: ProcessSnapshotObserverHandle<S::Entry>) {
        let current_refresh_time = if self.timer.is_running() {
            self.timer.current_delay()
        } else {
            Duration::MAX
        };
        let desired = observer.borrow().desired_refresh_time();
        self.observers.push(observer);

        // Only refresh the timer if this observer requires a higher refresh rate.
        if desired > current_refresh_time {
            return;
        }
        self.refresh_timer(desired);
    }

    /// `RemoveObserver`. If the removed observer had the lowest desired refresh
    /// time, the rate is changed to the smallest of the remaining ones. Removing
    /// the last observer stops the refreshing.
    pub fn remove_observer(&mut self, observer: &ProcessSnapshotObserverHandle<S::Entry>) {
        self.observers.retain(|o| !Rc::ptr_eq(o, observer));

        let mut min_refresh_time = Duration::MAX;
        for remaining in &self.observers {
            min_refresh_time = min_refresh_time.min(remaining.borrow().desired_refresh_time());
        }
        self.refresh_timer(min_refresh_time);
    }

    /// Called when the timer fires. It is `RefreshSnapshot`, which is the callback
    /// of the C++ timer.
    pub fn on_timer_fired(&mut self) {
        self.refresh_snapshot();
    }

    /// `RefreshSnapshot`: takes the snapshot and delivers it to the observers.
    fn refresh_snapshot(&mut self) {
        let snapshot = self.source.snapshot();
        self.on_snapshot_refreshed(snapshot);
    }

    /// `OnSnapshotRefreshed`: caches the snapshot and notifies the observers. As in
    /// `ObserverList`, an observer that is removed before its turn is not called.
    fn on_snapshot_refreshed(&mut self, snapshot: Vec<S::Entry>) {
        self.snapshot = snapshot;
        let handles = self.observers.clone();
        for observer in handles {
            if !self.observers.iter().any(|o| Rc::ptr_eq(o, &observer)) {
                continue;
            }
            observer
                .borrow_mut()
                .on_process_snapshot_refreshed(&self.snapshot);
        }
    }

    /// `RefreshTimer`: sets the refresh rate to `new_refresh_time`. `Duration::MAX`
    /// stops the timer.
    fn refresh_timer(&mut self, new_refresh_time: Duration) {
        if new_refresh_time == Duration::MAX {
            self.timer.stop();
            return;
        }

        // The first observer, that is, when the timer is not running, triggers an
        // immediate refresh.
        if !self.timer.is_running() {
            self.refresh_snapshot();
        } else if new_refresh_time == self.timer.current_delay() {
            return;
        }
        self.timer.start(new_refresh_time);
    }
}

/// One process of the snapshot: the fields of `base::ProcessEntry` that this
/// server reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessEntry {
    /// The process id.
    pub pid: u32,
    /// The id of the parent process.
    pub parent_pid: u32,
    /// The name of the process. It is the `comm` field of `/proc/<pid>/stat`, which
    /// the kernel truncates, and not the executable path of the C++ entry.
    pub name: String,
}

/// The snapshot of the running processes, read from `/proc`. A process that ends
/// while the snapshot is taken is left out, as `base::ProcessIterator` does.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProcFsSnapshot;

impl ProcessSnapshotSource for ProcFsSnapshot {
    type Entry = ProcessEntry;

    fn snapshot(&mut self) -> Vec<ProcessEntry> {
        let Ok(dir) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        dir.flatten()
            .filter_map(|item| {
                let pid = item.file_name().to_str()?.parse::<u32>().ok()?;
                let stat = std::fs::read_to_string(item.path().join("stat")).ok()?;
                parse_stat(pid, &stat)
            })
            .collect()
    }
}

/// Reads a line of `/proc/<pid>/stat`: `pid (name) state ppid ...`. The name can
/// contain spaces and parentheses, so it ends at the last `)`.
fn parse_stat(pid: u32, stat: &str) -> Option<ProcessEntry> {
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let name = stat.get(open + 1..close)?.to_owned();
    let parent_pid = stat
        .get(close + 1..)?
        .split_whitespace()
        .nth(1)?
        .parse::<u32>()
        .ok()?;
    Some(ProcessEntry {
        pid,
        parent_pid,
        name,
    })
}

/// The timer of the process-wide server. It keeps the delay, and the caller
/// calls [`ProcessSnapshotServer::on_timer_fired`] when the delay has passed.
#[derive(Clone, Debug, Default)]
pub struct ManualTimer {
    running: bool,
    delay: Duration,
}

impl RepeatingTimer for ManualTimer {
    fn is_running(&self) -> bool {
        self.running
    }

    fn current_delay(&self) -> Duration {
        self.delay
    }

    fn start(&mut self, delay: Duration) {
        self.running = true;
        self.delay = delay;
    }

    fn stop(&mut self) {
        self.running = false;
    }
}

/// The server of the process-wide singleton.
pub type GlobalProcessSnapshotServer = ProcessSnapshotServer<ProcFsSnapshot, ManualTimer>;

thread_local! {
    static GLOBAL_SERVER: RefCell<GlobalProcessSnapshotServer> = RefCell::new(
        ProcessSnapshotServer::new(ProcFsSnapshot, ManualTimer::default()),
    );
}

/// `ProcessSnapshotServer::Get()`: runs `f` with the server of the current thread.
/// Each thread has its own server, since the singleton of the C++ code is used on
/// the UI thread only.
///
/// # Panics
///
/// Panics when `f` calls `get_process_snapshot_server` again, since the server is
/// borrowed while `f` runs. This includes observers that are called from `f`.
pub fn get_process_snapshot_server<R>(f: impl FnOnce(&mut GlobalProcessSnapshotServer) -> R) -> R {
    GLOBAL_SERVER.with(|server| f(&mut server.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// The snapshot source of the tests. Each entry is a process id.
    #[derive(Default)]
    struct FakeSource {
        calls: Rc<Cell<usize>>,
    }

    impl ProcessSnapshotSource for FakeSource {
        type Entry = u32;

        fn snapshot(&mut self) -> Vec<u32> {
            self.calls.set(self.calls.get() + 1);
            vec![1, 2, 3]
        }
    }

    /// The timer of the tests.
    #[derive(Default)]
    struct FakeTimer {
        running: bool,
        delay: Duration,
    }

    impl RepeatingTimer for FakeTimer {
        fn is_running(&self) -> bool {
            self.running
        }

        fn current_delay(&self) -> Duration {
            self.delay
        }

        fn start(&mut self, delay: Duration) {
            self.running = true;
            self.delay = delay;
        }

        fn stop(&mut self) {
            self.running = false;
        }
    }

    /// `TestObserver`: counts the refreshes that it receives.
    struct TestObserver {
        delay: ObserverDelay,
        refreshes: usize,
    }

    impl ProcessSnapshotObserver<u32> for TestObserver {
        fn desired_refresh_time(&self) -> Duration {
            self.delay.desired_refresh_time()
        }

        fn on_process_snapshot_refreshed(&mut self, snapshot: &[u32]) {
            assert_eq!(snapshot, [1, 2, 3]);
            self.refreshes += 1;
        }
    }

    fn observer(desired_secs: u64) -> Rc<RefCell<TestObserver>> {
        Rc::new(RefCell::new(TestObserver {
            delay: ObserverDelay::new(Duration::from_secs(desired_secs)),
            refreshes: 0,
        }))
    }

    fn handle(o: &Rc<RefCell<TestObserver>>) -> ProcessSnapshotObserverHandle<u32> {
        o.clone()
    }

    fn server() -> ProcessSnapshotServer<FakeSource, FakeTimer> {
        ProcessSnapshotServer::new(FakeSource::default(), FakeTimer::default())
    }

    /// `FirstObserverTriggersImmediateRefresh`.
    #[test]
    fn first_observer_triggers_immediate_refresh() {
        let mut server = server();
        let observer = observer(20);
        server.add_observer(handle(&observer));

        assert_eq!(observer.borrow().refreshes, 1);
        assert_eq!(server.snapshot(), [1, 2, 3]);
        server.remove_observer(&handle(&observer));
    }

    /// `AddRemoveObservers`.
    #[test]
    fn add_remove_observers() {
        let mut server = server();
        let observer1 = observer(10);
        let observer2 = observer(5);
        let observer3 = observer(20);

        server.add_observer(handle(&observer1));
        assert!(server.timer_for_testing().is_running());
        assert_eq!(
            server.timer_for_testing().current_delay(),
            Duration::from_secs(10)
        );

        // Adding an observer with a smaller delay updates the timer.
        server.add_observer(handle(&observer2));
        assert_eq!(
            server.timer_for_testing().current_delay(),
            Duration::from_secs(5)
        );

        // Adding an observer with a larger delay does not change the timer delay.
        server.add_observer(handle(&observer3));
        assert_eq!(
            server.timer_for_testing().current_delay(),
            Duration::from_secs(5)
        );

        // Removing an observer with a delay larger than the minimum does not
        // change the timer delay.
        server.remove_observer(&handle(&observer3));
        assert_eq!(
            server.timer_for_testing().current_delay(),
            Duration::from_secs(5)
        );

        // Removing the observer with the minimum delay picks the next minimum.
        server.remove_observer(&handle(&observer2));
        assert_eq!(
            server.timer_for_testing().current_delay(),
            Duration::from_secs(10)
        );

        // Removing the last observer stops the timer.
        server.remove_observer(&handle(&observer1));
        assert!(!server.timer_for_testing().is_running());
    }

    /// An observer of the global server, which records whether the snapshot has
    /// the process of the test.
    struct SelfFinder {
        delay: ObserverDelay,
        found_self: bool,
        refreshes: usize,
    }

    impl ProcessSnapshotObserver<ProcessEntry> for SelfFinder {
        fn desired_refresh_time(&self) -> Duration {
            self.delay.desired_refresh_time()
        }

        fn on_process_snapshot_refreshed(&mut self, snapshot: &[ProcessEntry]) {
            let own_pid = std::process::id();
            self.found_self = snapshot.iter().any(|entry| entry.pid == own_pid);
            self.refreshes += 1;
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn global_server_snapshot_has_the_process_of_the_test() {
        let finder = Rc::new(RefCell::new(SelfFinder {
            delay: ObserverDelay::new(Duration::from_secs(30)),
            found_self: false,
            refreshes: 0,
        }));
        let handle: ProcessSnapshotObserverHandle<ProcessEntry> = finder.clone();
        get_process_snapshot_server(|server| server.add_observer(handle.clone()));

        assert_eq!(finder.borrow().refreshes, 1);
        assert!(finder.borrow().found_self);
        get_process_snapshot_server(|server| server.remove_observer(&handle));
    }

    /// `Get()` gives the same server on every call of a thread.
    #[cfg(target_os = "linux")]
    #[test]
    fn global_server_is_shared_by_calls_of_a_thread() {
        let finder: ProcessSnapshotObserverHandle<ProcessEntry> =
            Rc::new(RefCell::new(SelfFinder {
                delay: ObserverDelay::new(Duration::from_secs(30)),
                found_self: false,
                refreshes: 0,
            }));
        get_process_snapshot_server(|server| {
            assert!(!server.timer_for_testing().is_running());
            server.add_observer(finder.clone());
        });
        get_process_snapshot_server(|server| {
            assert!(server.timer_for_testing().is_running());
            assert_eq!(
                server.timer_for_testing().current_delay(),
                Duration::from_secs(30)
            );
            server.remove_observer(&finder);
            assert!(!server.timer_for_testing().is_running());
        });
    }

    #[test]
    fn parse_stat_reads_the_name_and_the_parent() {
        let entry = parse_stat(42, "42 (my (odd) name) S 7 42 42 0 -1").expect("a stat line");
        assert_eq!(entry.pid, 42);
        assert_eq!(entry.parent_pid, 7);
        assert_eq!(entry.name, "my (odd) name");
        assert_eq!(parse_stat(42, "42 (short"), None);
    }

    #[test]
    fn observer_delay_keeps_the_desired_time() {
        let delay = ObserverDelay::new(Duration::from_secs(5));
        assert_eq!(delay.desired_refresh_time(), Duration::from_secs(5));
        assert_eq!(
            ObserverDelay::default().desired_refresh_time(),
            Duration::ZERO
        );
    }
}
