// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/structured/external_metrics.{h,cc}`.
//!
//! `ExternalMetrics` reads the structured metrics that ChromeOS saves in a
//! directory, adds them to the events of the upload, and deletes the files.
//! When recording is disabled, the events are dropped and the files deleted.
//!
//! Differences from the C++:
//!
//! - The C++ reads the directory on a background sequenced task runner and
//!   posts the callback back. Here the directory is read on the calling
//!   thread, and the callback is posted to the [`TaskQueue`] that the
//!   constructor takes. The order of the callbacks and the delays are the
//!   same.
//! - `flock` has no equivalent in `std`. The caller supplies the lock as a
//!   [`FileLock`]. The lock is taken on the open file, and released after the
//!   file is deleted, as in C++.
//! - The C++ `LOG(ERROR)` and `VLOG` messages are not ported, since this crate
//!   has no logging. Errors are handled as the C++ does, but not reported.
//! - The feature values are read from the [`FeatureList`] that the constructor
//!   takes, not from a global feature list.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::strings::{string_to_int, trim_ascii_whitespace};
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::components::metrics::structured::proto::event_storage::EventsProto;
use chromium_proto::third_party::metrics_proto::structured_data::StructuredEventProto;
use chromium_proto::wire::Message;
use components_metrics_s2::structured::structured_metrics_features::{
    get_disabled_projects, get_file_limit_per_scan, get_file_size_byte_limit,
};
use components_metrics_s4::structured::histogram_util::{
    log_dropped_external_metrics, log_dropped_project_external_metrics, log_event_file_size_kb,
    log_num_files_per_external_metrics_scan, log_produced_project_external_metrics,
};

/// `ExternalMetrics::MetricsCollectedCallback`.
pub type MetricsCollectedCallback = Rc<dyn Fn(&EventsProto)>;

/// The lock that `ReadAndDeleteEvents` takes on each event file with
/// `flock(LOCK_EX)`, and releases with `flock(LOCK_UN)`. `std` has no `flock`,
/// so the caller supplies it, for example with a call to `libc::flock` on the
/// file descriptor.
pub trait FileLock {
    /// Takes the exclusive lock of `file`, as `flock(fd, LOCK_EX)` does. This
    /// waits until the lock is free.
    fn lock_exclusive(&self, file: &File) -> std::io::Result<()>;
    /// Releases the lock of `file`, as `flock(fd, LOCK_UN)` does.
    fn unlock(&self, file: &File) -> std::io::Result<()>;
}

/// `ExternalMetrics`: reads structured metrics saved by ChromeOS and uploads
/// them on its behalf.
pub struct ExternalMetrics {
    inner: Rc<Inner>,
}

struct Inner {
    recording_enabled: Cell<bool>,
    events_directory: PathBuf,
    collection_interval: TimeDelta,
    callback: MetricsCollectedCallback,
    /// `disallowed_projects_`: a cache of `GetDisabledProjects()`.
    disallowed_projects: RefCell<BTreeSet<u64>>,
    queue: TaskQueue,
    features: Rc<FeatureList>,
    histograms: Histograms,
    lock: Rc<dyn FileLock>,
}

impl ExternalMetrics {
    /// `ExternalMetrics::ExternalMetrics`: schedules the first collection on
    /// `queue`, and reads the list of disallowed projects from `features`.
    pub fn new(
        events_directory: PathBuf,
        collection_interval: TimeDelta,
        callback: MetricsCollectedCallback,
        queue: TaskQueue,
        features: Rc<FeatureList>,
        histograms: Histograms,
        lock: Rc<dyn FileLock>,
    ) -> Self {
        let inner = Rc::new(Inner {
            recording_enabled: Cell::new(false),
            events_directory,
            collection_interval,
            callback,
            disallowed_projects: RefCell::new(BTreeSet::new()),
            queue,
            features,
            histograms,
            lock,
        });
        schedule_collector(&inner);
        cache_disallowed_projects_set(&inner);
        ExternalMetrics { inner }
    }

    /// `AddDisallowedProjectForTest`.
    pub fn add_disallowed_project_for_test(&self, project_name_hash: u64) {
        self.inner
            .disallowed_projects
            .borrow_mut()
            .insert(project_name_hash);
    }

    /// `EnableRecording`.
    pub fn enable_recording(&self) {
        self.inner.recording_enabled.set(true);
    }

    /// `DisableRecording`.
    pub fn disable_recording(&self) {
        self.inner.recording_enabled.set(false);
    }
}

/// `ScheduleCollector`: posts `CollectEventsAndReschedule` after the interval.
/// The task holds only a weak reference, so it does nothing once the
/// `ExternalMetrics` is dropped, as the C++ weak pointer does.
fn schedule_collector(inner: &Rc<Inner>) {
    let weak: Weak<Inner> = Rc::downgrade(inner);
    inner
        .queue
        .post_delayed(inner.collection_interval, move || {
            if let Some(strong) = weak.upgrade() {
                collect_events_and_reschedule(&strong);
            }
        });
}

/// `CollectEventsAndReschedule`.
fn collect_events_and_reschedule(inner: &Rc<Inner>) {
    collect_events(inner);
    schedule_collector(inner);
}

/// `CollectEvents`: the read happens here, and the callback runs later on the
/// queue, as the `PostTaskAndReplyWithResult` reply does.
fn collect_events(inner: &Inner) {
    let proto = {
        let disallowed = inner.disallowed_projects.borrow();
        read_and_delete_events(
            &inner.events_directory,
            &disallowed,
            inner.recording_enabled.get(),
            &inner.features,
            &inner.histograms,
            inner.lock.as_ref(),
        )
    };
    let callback = Rc::clone(&inner.callback);
    inner.queue.post(move || callback(&proto));
}

/// `CacheDisallowedProjectsSet`: parses the comma separated list of hashes.
/// Only values that parse completely are kept.
fn cache_disallowed_projects_set(inner: &Inner) {
    let disallowed_list = get_disabled_projects(&inner.features);
    if disallowed_list.is_empty() {
        return;
    }
    let mut disallowed = inner.disallowed_projects.borrow_mut();
    for value in disallowed_list.split(',') {
        // SplitString with TRIM_WHITESPACE and SPLIT_WANT_NONEMPTY.
        let value = trim_ascii_whitespace(value);
        if value.is_empty() {
            continue;
        }
        if let Some(project_name_hash) = string_to_int::<u64>(value) {
            disallowed.insert(project_name_hash);
        }
    }
}

/// `Platform2ProjectName`: the name of a ChromeOS project in the histograms.
fn platform2_project_name(project_name_hash: u64) -> &'static str {
    match project_name_hash {
        827233605053062635 => "AudioPeripheral",
        524369188505453537 => "AudioPeripheralInfo",
        9074739597929991885 => "Bluetooth",
        1745381000935843040 => "BluetoothDevice",
        11181229631788078243 => "BluetoothChipset",
        8206859287963243715 => "Cellular",
        11294265225635075664 => "HardwareVerifier",
        4905803635010729907 => "RollbackEnterprise",
        9675127341789951965 => "Rmad",
        4690103929823698613 => "WiFiChipset",
        17922303533051575891 => "UsbDevice",
        1370722622176744014 => "UsbError",
        17319042894491683836 => "UsbPdDevice",
        6962789877417678651 => "UsbSession",
        4320592646346933548 => "WiFi",
        7302676440391025918 => "WiFiAP",
        _ => "UNKNOWN",
    }
}

/// `ProcessEventProtosProjectCounts`: counts the events of each project, both
/// the `uma_events` and the `events`.
fn process_event_protos_project_counts(
    project_count_map: &mut BTreeMap<u64, i32>,
    proto: &EventsProto,
) {
    for event in proto.uma_events.iter().chain(proto.events.iter()) {
        let count = project_count_map
            .entry(event.project_name_hash())
            .or_insert(0);
        *count = count.saturating_add(1);
    }
}

/// `FilterEvents`: removes the events of the disallowed projects, in order.
fn filter_events(events: &mut Vec<StructuredEventProto>, disallowed: &BTreeSet<u64>) {
    events.retain(|event| !disallowed.contains(&event.project_name_hash()));
}

/// `FilterProto`: returns whether any event is left.
fn filter_proto(proto: &mut EventsProto, disallowed: &BTreeSet<u64>) -> bool {
    filter_events(&mut proto.uma_events, disallowed);
    filter_events(&mut proto.events, disallowed);
    !proto.uma_events.is_empty() || !proto.events.is_empty()
}

/// `DeleteFileAndUnlock`: deletes the file, then releases its lock. The lock
/// is released even if the delete fails.
fn delete_file_and_unlock(path: &Path, fd: &File, lock: &dyn FileLock) {
    let _ = fs::remove_file(path);
    let _ = lock.unlock(fd);
}

/// `ReadAndDeleteEvents`: reads every event file of `directory` and deletes
/// it. Files that cannot be opened, locked or parsed are skipped. Files that
/// are too big, or that come after the file limit, are read and dropped.
fn read_and_delete_events(
    directory: &Path,
    disallowed_projects: &BTreeSet<u64>,
    recording_enabled: bool,
    features: &FeatureList,
    histograms: &Histograms,
    lock: &dyn FileLock,
) -> EventsProto {
    let mut result = EventsProto::default();
    if !directory.is_dir() {
        return result;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return result;
    };
    let file_limit = get_file_limit_per_scan(features);
    let size_limit = get_file_size_byte_limit(features);

    let mut file_counter: i32 = 0;
    let mut dropped_events: i32 = 0;
    let mut dropped_projects_count: BTreeMap<u64, i32> = BTreeMap::new();
    let mut produced_projects_count: BTreeMap<u64, i32> = BTreeMap::new();

    for entry in entries {
        // A failed read of the directory ends the scan, as readdir does.
        let Ok(entry) = entry else {
            break;
        };
        let path = directory.join(entry.file_name());
        // Opening the file for reading first, as the C++ does, before GetInfo.
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let Ok(info) = file.metadata() else {
            continue;
        };
        if info.is_dir() {
            continue;
        }
        let Ok(fd) = OpenOptions::new().read(true).write(true).open(&path) else {
            continue;
        };
        if lock.lock_exclusive(&fd).is_err() {
            continue;
        }

        // If recording is disabled, delete the file before reading.
        if !recording_enabled {
            delete_file_and_unlock(&path, &fd, lock);
            continue;
        }

        file_counter = file_counter.saturating_add(1);
        let size = i64::try_from(info.len()).unwrap_or(i64::MAX);
        log_event_file_size_kb(histograms, size / 1024);

        // If the file size exceeds the limit, drop the payload.
        if size > i64::from(size_limit) {
            delete_file_and_unlock(&path, &fd, lock);
            continue;
        }

        let read = fs::read(&path);
        // Delete the file regardless of whether the read succeeded or failed.
        delete_file_and_unlock(&path, &fd, lock);
        let Some(mut proto) = read.ok().and_then(|bytes| EventsProto::decode(&bytes).ok()) else {
            continue;
        };

        // Count all events of the proto, before the limit and the filter.
        process_event_protos_project_counts(&mut produced_projects_count, &proto);

        // There may be too many files to hold in memory.
        if file_counter > file_limit {
            dropped_events = dropped_events.saturating_add(1);
            process_event_protos_project_counts(&mut dropped_projects_count, &proto);
            continue;
        }

        // Events are also dropped if their project is not allowed.
        if !filter_proto(&mut proto, disallowed_projects) {
            continue;
        }
        result.uma_events.extend(proto.uma_events);
        result.events.extend(proto.events);
    }

    if recording_enabled {
        log_dropped_external_metrics(histograms, dropped_events);
        // A project that was not seen is not logged.
        for (project, count) in &produced_projects_count {
            log_produced_project_external_metrics(
                histograms,
                platform2_project_name(*project),
                *count,
            );
        }
        for (project, count) in &dropped_projects_count {
            log_dropped_project_external_metrics(
                histograms,
                platform2_project_name(*project),
                *count,
            );
        }
    }
    log_num_files_per_external_metrics_scan(histograms, file_counter);
    result
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    use components_metrics_s2::structured::structured_metrics_features::STRUCTURED_METRICS;
    use components_metrics_s4::structured::histogram_util::{
        EXTERNAL_METRICS_DROPPED_HISTOGRAM_PREFIX, EXTERNAL_METRICS_PRODUCED_HISTOGRAM_PREFIX,
    };

    use super::*;

    /// A lock for the tests. They run one scan at a time, with no other
    /// process that writes the files, so there is nothing to wait for.
    struct NoLock;

    impl FileLock for NoLock {
        fn lock_exclusive(&self, _file: &File) -> std::io::Result<()> {
            Ok(())
        }
        fn unlock(&self, _file: &File) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A directory that is removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("external-metrics-test-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create test directory");
            TempDir(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn write(&self, name: &str, bytes: &[u8]) {
            let mut file = File::create(self.0.join(name)).expect("create file");
            file.write_all(bytes).expect("write file");
        }

        fn is_empty(&self) -> bool {
            fs::read_dir(&self.0)
                .expect("read directory")
                .next()
                .is_none()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// `MakeTestingProto`: one `uma_events` message for each id.
    fn make_testing_proto(ids: &[u64], project_name_hash: u64) -> EventsProto {
        let uma_events = ids
            .iter()
            .map(|id| StructuredEventProto {
                project_name_hash: Some(project_name_hash),
                profile_event_id: Some(*id),
                ..Default::default()
            })
            .collect();
        EventsProto {
            uma_events,
            ..Default::default()
        }
    }

    /// `AssertEqualsTestingProto`.
    fn assert_equals_testing_proto(proto: &EventsProto, ids: &[u64]) {
        assert_eq!(proto.uma_events.len(), ids.len());
        assert!(proto.events.is_empty());
        for (event, id) in proto.uma_events.iter().zip(ids) {
            assert_eq!(event.profile_event_id(), *id);
            assert!(!event.has_event_name_hash());
            assert!(event.metrics.is_empty());
        }
    }

    fn uma_ids(proto: &EventsProto) -> Vec<u64> {
        proto
            .uma_events
            .iter()
            .map(|event| event.profile_event_id())
            .collect()
    }

    /// The test fixture: `ExternalMetricsTest`.
    struct Fixture {
        dir: TempDir,
        features: FeatureList,
        queue: TaskQueue,
        histograms: Histograms,
        collected: Rc<RefCell<Option<EventsProto>>>,
        external_metrics: Option<ExternalMetrics>,
    }

    impl Fixture {
        fn new() -> Self {
            Fixture {
                dir: TempDir::new(),
                features: FeatureList::default(),
                queue: TaskQueue::default(),
                histograms: Histograms::default(),
                collected: Rc::new(RefCell::new(None)),
                external_metrics: None,
            }
        }

        /// `Init`: creates the object and enables recording.
        fn init(&mut self) {
            let collected = Rc::clone(&self.collected);
            let callback: MetricsCollectedCallback = Rc::new(move |proto: &EventsProto| {
                *collected.borrow_mut() = Some(proto.clone());
            });
            // The collection interval is one hour, so no scheduled scan runs.
            let external_metrics = ExternalMetrics::new(
                self.dir.path().to_path_buf(),
                TimeDelta::from_hours(1),
                callback,
                self.queue.clone(),
                Rc::new(self.features.clone()),
                self.histograms.clone(),
                Rc::new(NoLock),
            );
            external_metrics.enable_recording();
            self.external_metrics = Some(external_metrics);
        }

        fn external(&self) -> &ExternalMetrics {
            self.external_metrics.as_ref().expect("initialized")
        }

        fn write_proto(&self, name: &str, proto: &EventsProto) {
            self.dir.write(name, &proto.encode());
        }

        /// `CollectEvents`: scans, then runs the posted callback.
        fn collect_events(&self) {
            collect_events(&self.external().inner);
            self.queue.run_until_idle();
            assert!(self.collected.borrow().is_some());
        }

        fn take_collected(&self) -> EventsProto {
            self.collected.borrow_mut().take().expect("collected")
        }

        fn set_limit(&mut self, name: &str, value: &str) {
            self.features.set_enabled(&STRUCTURED_METRICS, true);
            self.features.set_param(&STRUCTURED_METRICS, name, value);
        }
    }

    fn histogram_sum(histograms: &Histograms, name: &str) -> i64 {
        histograms.samples(name).iter().sum()
    }

    #[test]
    fn read_one_file() {
        let mut f = Fixture::new();
        f.write_proto("myproto", &make_testing_proto(&[111, 222, 333], 0));
        f.init();
        f.collect_events();
        // We should have correctly picked up the three events.
        assert_equals_testing_proto(&f.take_collected(), &[111, 222, 333]);
        // And the directory should now be empty.
        assert!(f.dir.is_empty());
    }

    #[test]
    fn read_many_files() {
        let mut f = Fixture::new();
        f.write_proto("first", &make_testing_proto(&[111, 222, 333], 0));
        f.write_proto("second", &make_testing_proto(&[444, 555, 666], 0));
        f.write_proto("third", &make_testing_proto(&[777, 888, 999], 0));
        f.init();
        f.collect_events();
        // The order of the files is not guaranteed, so compare sorted ids.
        let mut ids = uma_ids(&f.take_collected());
        ids.sort_unstable();
        assert_eq!(ids, vec![111, 222, 333, 444, 555, 666, 777, 888, 999]);
        assert!(f.dir.is_empty());
    }

    #[test]
    fn read_zero_files() {
        let mut f = Fixture::new();
        f.init();
        f.collect_events();
        // We should have an empty proto, and the directory is still empty.
        assert_equals_testing_proto(&f.take_collected(), &[]);
        assert!(f.dir.is_empty());
    }

    #[test]
    fn collect_twice() {
        let mut f = Fixture::new();
        f.init();
        f.write_proto("first", &make_testing_proto(&[111, 222, 333], 0));
        f.collect_events();
        assert_equals_testing_proto(&f.take_collected(), &[111, 222, 333]);
        f.write_proto("first", &make_testing_proto(&[444], 0));
        f.collect_events();
        assert_equals_testing_proto(&f.take_collected(), &[444]);
    }

    #[test]
    fn handle_corrupt_file() {
        let mut f = Fixture::new();
        f.init();
        f.dir.write("invalid", b"surprise i'm not a proto");
        f.write_proto("valid", &make_testing_proto(&[111, 222, 333], 0));
        f.collect_events();
        assert_equals_testing_proto(&f.take_collected(), &[111, 222, 333]);
        // Should have deleted the invalid file too.
        assert!(f.dir.is_empty());
    }

    #[test]
    fn file_number_read_capped_and_discarded() {
        let mut f = Fixture::new();
        // File limit is set to 2. The third file is read, dropped and deleted.
        f.set_limit("file_limit", "2");
        f.init();
        f.write_proto("first", &make_testing_proto(&[111], 0));
        f.write_proto("second", &make_testing_proto(&[222], 0));
        f.write_proto("third", &make_testing_proto(&[333], 0));
        f.collect_events();
        // The number of events is capped at the file limit, since each file
        // holds one event.
        assert_eq!(f.take_collected().uma_events.len(), 2);
        assert!(f.dir.is_empty());
    }

    #[test]
    fn filter_disallowed_projects() {
        let mut f = Fixture::new();
        f.init();
        f.external().add_disallowed_project_for_test(2);
        // Add 3 events with a project of 1 and 2.
        f.write_proto("first", &make_testing_proto(&[111], 1));
        f.write_proto("second", &make_testing_proto(&[222], 2));
        f.write_proto("third", &make_testing_proto(&[333], 1));
        f.collect_events();
        // The event of project 2 is filtered out.
        let mut ids = uma_ids(&f.take_collected());
        ids.sort_unstable();
        assert_eq!(ids, vec![111, 333]);
        assert!(f.dir.is_empty());
    }

    #[test]
    fn dropped_events_when_disabled() {
        let mut f = Fixture::new();
        f.init();
        f.external().disable_recording();
        f.write_proto("first", &make_testing_proto(&[111], 1));
        f.write_proto("second", &make_testing_proto(&[222], 2));
        f.write_proto("third", &make_testing_proto(&[333], 1));
        f.collect_events();
        // No events should have been collected.
        assert_eq!(f.take_collected().uma_events.len(), 0);
        assert!(f.dir.is_empty());
    }

    #[test]
    fn produced_and_dropped_event_metric_collected() {
        let mut f = Fixture::new();
        f.set_limit("file_limit", "5");
        f.init();
        // Generate 9 events of project WiFi.
        let wifi = 4320592646346933548;
        for id in 0..9u64 {
            f.write_proto(&format!("event{id}"), &make_testing_proto(&[id], wifi));
        }
        f.collect_events();
        // 9 files are processed and 4 events are dropped.
        let produced = format!("{EXTERNAL_METRICS_PRODUCED_HISTOGRAM_PREFIX}WiFi");
        let dropped = format!("{EXTERNAL_METRICS_DROPPED_HISTOGRAM_PREFIX}WiFi");
        assert_eq!(histogram_sum(&f.histograms, &produced), 9);
        assert_eq!(histogram_sum(&f.histograms, &dropped), 4);
        // There should be `file_limit` events. The rest should have been dropped.
        assert_eq!(f.take_collected().uma_events.len(), 5);
        assert!(f.dir.is_empty());
    }
}
