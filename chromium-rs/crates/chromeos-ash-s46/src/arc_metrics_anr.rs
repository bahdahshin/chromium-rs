// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/metrics/arc_metrics_anr.{h,cc}`.
//!
//! Counts the ANRs (application not responding) that ARC reports. The
//! histograms go to the [`Histograms`] that the caller passes in, and the timers
//! run on the [`TaskQueue`] that the caller passes in, so that tests can move time.
//!
//! The count of the first ten minutes after start is kept in the preferences, so
//! that a session which ends early is still reported on the next start.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromeos_ash_s38::arc_prefs;
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use components_prefs_s2::pref_service::PrefService;

use crate::anr_mojom::{Anr, AnrSource};

/// ANR count for the first 10 minutes after start.
const MAX_START_PERIOD_DURATION: TimeDelta = TimeDelta::from_minutes(10);
/// A session shorter than this is discarded, so its count is not reported.
const MIN_START_PERIOD_DURATION: TimeDelta = TimeDelta::from_minutes(2);
/// The ANR rate is reported once per this interval.
const RATE_INTERVAL: TimeDelta = TimeDelta::from_hours(4);
/// The pending duration is updated once per this interval.
const UPDATE_INTERVAL: TimeDelta = TimeDelta::from_minutes(5);
const START_PERIOD_HISTOGRAM: &str = "Arc.Anr.First10MinutesAfterStart";
const REGULAR_PERIOD_HISTOGRAM: &str = "Arc.Anr.Per4Hours";

const APP_TYPE_ARC_APP_LAUNCHER: &str = "ArcAppLauncher";
const APP_TYPE_ARC_OTHER: &str = "ArcOther";
const APP_TYPE_FIRST_PARTY: &str = "FirstParty";
const APP_TYPE_GMS_CORE: &str = "GmsCore";
const APP_TYPE_PLAY_STORE: &str = "PlayStore";
const APP_TYPE_SYSTEM_SERVER: &str = "SystemServer";
const APP_TYPE_SYSTEM: &str = "SystemApp";
const APP_TYPE_OTHER: &str = "Other";

/// `SourceToTableName`: the name of the ANR source in the histogram names. An
/// unknown source is recorded as "Other".
fn source_to_table_name(value: AnrSource) -> &'static str {
    match value {
        AnrSource::OTHER => APP_TYPE_OTHER,
        AnrSource::SYSTEM_SERVER => APP_TYPE_SYSTEM_SERVER,
        AnrSource::SYSTEM_APP => APP_TYPE_SYSTEM,
        AnrSource::GMS_CORE => APP_TYPE_GMS_CORE,
        AnrSource::PLAY_STORE => APP_TYPE_PLAY_STORE,
        AnrSource::FIRST_PARTY => APP_TYPE_FIRST_PARTY,
        AnrSource::ARC_OTHER => APP_TYPE_ARC_OTHER,
        AnrSource::ARC_APP_LAUNCHER => APP_TYPE_ARC_APP_LAUNCHER,
        _ => APP_TYPE_OTHER,
    }
}

/// `RecordUmaWithSuffix`: records `count` under `name`, and under `name` followed
/// by the suffix when the boot type is known.
///
/// The C++ `UmaHistogramExactLinear` also has an exclusive maximum of 64
/// (`kForPeriodMaxCount`). The [`Histograms`] stand-in keeps the samples only,
/// so the maximum is not passed on.
fn record_uma_with_suffix(histograms: &Histograms, name: &str, count: i32, uma_suffix: &str) {
    histograms.record(name, i64::from(count));
    if uma_suffix.is_empty() {
        // The boot type is unknown, so there is no suffixed histogram.
        return;
    }
    // In addition to e.g. Arc.Anr.Per4Hours, record e.g.
    // Arc.Anr.Per4Hours.FirstBootAfterUpdate.
    histograms.record(&format!("{name}{uma_suffix}"), i64::from(count));
}

/// The state that the timers and the object share.
struct Shared {
    prefs: Rc<PrefService>,
    histograms: Histograms,
    /// ANR count for the first 10 minutes after start.
    count_10min_after_start: Cell<i32>,
    /// Set in case `count_10min_after_start` is pending and has to be persisted
    /// on restart. Once the ANR count on start is reported, this is cleared.
    log_on_start_pending: Cell<bool>,
    uma_suffix: RefCell<String>,
}

impl Shared {
    fn log_on_start(&self) {
        record_uma_with_suffix(
            &self.histograms,
            START_PERIOD_HISTOGRAM,
            self.count_10min_after_start.get(),
            &self.uma_suffix.borrow(),
        );
        // The ANR count on start is already reported for this session.
        self.log_on_start_pending.set(false);
    }

    fn update_rate(&self) {
        let mut duration =
            self.prefs.get_time_delta(arc_prefs::ANR_PENDING_DURATION) + UPDATE_INTERVAL;
        if duration >= RATE_INTERVAL {
            duration = TimeDelta::ZERO;
            record_uma_with_suffix(
                &self.histograms,
                REGULAR_PERIOD_HISTOGRAM,
                self.prefs.get_integer(arc_prefs::ANR_PENDING_COUNT),
                &self.uma_suffix.borrow(),
            );
            self.prefs.set_integer(arc_prefs::ANR_PENDING_COUNT, 0);
        }
        self.prefs
            .set_time_delta(arc_prefs::ANR_PENDING_DURATION, duration);
    }

    fn set_log_on_start_pending(&self) {
        self.log_on_start_pending.set(true);
    }
}

/// A one-shot timer: runs its task once, unless it is started again or dropped.
struct OneShotTimer {
    queue: TaskQueue,
    id: Option<TaskId>,
}

impl OneShotTimer {
    fn new(queue: TaskQueue) -> Self {
        Self { queue, id: None }
    }

    fn start(&mut self, delay: TimeDelta, task: impl FnOnce() + 'static) {
        self.stop();
        self.id = Some(self.queue.post_delayed(delay, task));
    }

    fn stop(&mut self) {
        if let Some(id) = self.id.take() {
            self.queue.cancel(id);
        }
    }
}

impl Drop for OneShotTimer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A repeating timer: runs its task every interval until it is stopped or
/// dropped. The pending task is kept in `id`, so that a drop can cancel it.
struct RepeatingTimer {
    queue: TaskQueue,
    id: Rc<Cell<Option<TaskId>>>,
}

impl RepeatingTimer {
    fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            id: Rc::new(Cell::new(None)),
        }
    }

    fn start(&mut self, interval: TimeDelta, task: impl Fn() + 'static) {
        self.stop();
        schedule_repeating(
            self.queue.clone(),
            Rc::clone(&self.id),
            interval,
            Rc::new(task),
        );
    }

    fn stop(&mut self) {
        if let Some(id) = self.id.take() {
            self.queue.cancel(id);
        }
    }
}

impl Drop for RepeatingTimer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Posts the next run of a repeating timer and keeps its id.
fn schedule_repeating(
    queue: TaskQueue,
    id: Rc<Cell<Option<TaskId>>>,
    interval: TimeDelta,
    task: Rc<dyn Fn()>,
) {
    let next_queue = queue.clone();
    let next_id = Rc::clone(&id);
    let task_id = queue.post_delayed(interval, move || {
        next_id.set(None);
        task();
        schedule_repeating(next_queue, next_id, interval, task);
    });
    id.set(Some(task_id));
}

/// `arc::ArcMetricsAnr`.
pub struct ArcMetricsAnr {
    shared: Rc<Shared>,
    // These are read only by their `Drop`, which cancels the pending task.
    _start_timer: OneShotTimer,
    _pending_start_timer: OneShotTimer,
    _period_updater: RepeatingTimer,
}

impl ArcMetricsAnr {
    /// Starts the timers on `queue`. The counts go to `histograms`, and the
    /// persisted counts are kept in `prefs`.
    pub fn new(queue: TaskQueue, prefs: Rc<PrefService>, histograms: Histograms) -> Self {
        let shared = Rc::new(Shared {
            prefs,
            histograms,
            count_10min_after_start: Cell::new(0),
            log_on_start_pending: Cell::new(false),
            uma_suffix: RefCell::new(String::new()),
        });

        let mut pending_start_timer = OneShotTimer::new(queue.clone());
        let pending_shared = Rc::downgrade(&shared);
        pending_start_timer.start(MIN_START_PERIOD_DURATION, move || {
            if let Some(shared) = pending_shared.upgrade() {
                shared.set_log_on_start_pending();
            }
        });

        let mut start_timer = OneShotTimer::new(queue.clone());
        let start_shared = Rc::downgrade(&shared);
        start_timer.start(MAX_START_PERIOD_DURATION, move || {
            if let Some(shared) = start_shared.upgrade() {
                shared.log_on_start();
            }
        });

        let mut period_updater = RepeatingTimer::new(queue);
        let period_shared = Rc::downgrade(&shared);
        period_updater.start(UPDATE_INTERVAL, move || {
            if let Some(shared) = period_shared.upgrade() {
                shared.update_rate();
            }
        });

        Self {
            shared,
            _start_timer: start_timer,
            _pending_start_timer: pending_start_timer,
            _period_updater: period_updater,
        }
    }

    /// `ArcMetricsAnr::Report`: records an ANR.
    pub fn report(&self, anr: Anr) {
        // Retire these in favor of the ANR rate (see the bug in the C++ source).
        self.shared
            .histograms
            .record("Arc.Anr.Overall", i64::from(anr.anr_type.0));
        self.shared.histograms.record(
            &format!("Arc.Anr.{}", source_to_table_name(anr.source)),
            i64::from(anr.anr_type.0),
        );
        let count = self.shared.count_10min_after_start.get();
        self.shared
            .count_10min_after_start
            .set(count.saturating_add(1));
        let prefs = &self.shared.prefs;
        prefs.set_integer(
            arc_prefs::ANR_PENDING_COUNT,
            prefs
                .get_integer(arc_prefs::ANR_PENDING_COUNT)
                .saturating_add(1),
        );
    }

    /// `set_uma_suffix`: the suffix of the histograms of this boot type.
    pub fn set_uma_suffix(&mut self, uma_suffix: &str) {
        *self.shared.uma_suffix.borrow_mut() = uma_suffix.to_string();
    }
}

impl Drop for ArcMetricsAnr {
    fn drop(&mut self) {
        if self.shared.log_on_start_pending.get() {
            // The session is shorter than MAX_START_PERIOD_DURATION, but longer
            // than MIN_START_PERIOD_DURATION.
            record_uma_with_suffix(
                &self.shared.histograms,
                START_PERIOD_HISTOGRAM,
                self.shared.count_10min_after_start.get(),
                &self.shared.uma_suffix.borrow(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::observers::ObserverList;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;
    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
    use components_prefs_s1::pref_registry::{PrefRegistry, NO_REGISTRATION_FLAGS};
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;

    use crate::anr_mojom::{Anr, AnrSource, AnrType};

    /// A user pref store that keeps its values in memory. It is always loaded.
    /// The preferences crate keeps its own copy for its tests, which is not
    /// exported.
    #[derive(Default)]
    struct MemoryPrefStore {
        values: std::cell::RefCell<Dict>,
        observers: ObserverList<dyn PrefStoreObserver>,
    }

    impl PrefStore for MemoryPrefStore {
        fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.add(observer);
        }
        fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.remove(observer);
        }
        fn has_observers(&self) -> bool {
            !self.observers.is_empty()
        }
        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }
        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
            self.report_value_changed(key, flags);
        }
        fn remove_value(&self, key: &str, flags: u32) {
            if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
                self.report_value_changed(key, flags);
            }
        }
        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }
        fn report_value_changed(&self, key: &str, _flags: u32) {
            self.observers
                .notify(|observer| observer.on_pref_value_changed(key));
        }
        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }
        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            let dotted = format!("{prefix}.");
            self.values
                .borrow_mut()
                .retain(|key, _| key != prefix && !key.starts_with(&dotted));
        }
    }

    impl PersistentPrefStore for MemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }
        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }
        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }
        fn read_prefs_async(
            &self,
            _error_delegate: Option<
                Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
            >,
        ) {
        }
        fn schedule_pending_lossy_writes(&self) {}
        fn on_store_deletion_from_disk(&self) {}
        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// Builds a preferences service on the memory store, with the two ANR
    /// preferences registered with their defaults as in the ARC preferences.
    fn make_prefs() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            arc_prefs::ANR_PENDING_COUNT,
            Value::Int(0),
            NO_REGISTRATION_FLAGS,
            components_prefs_s1::pref_registry::RegisteredPrefType::Other,
        );
        registry.register_preference(
            arc_prefs::ANR_PENDING_DURATION,
            Value::String("0".to_string()),
            NO_REGISTRATION_FLAGS,
            components_prefs_s1::pref_registry::RegisteredPrefType::Other,
        );
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        factory.create(registry)
    }

    /// The app types of the histogram names, and "Overall".
    const APP_TYPES: [&str; 9] = [
        "ArcAppLauncher",
        "ArcOther",
        "FirstParty",
        "GmsCore",
        "PlayStore",
        "SystemServer",
        "SystemApp",
        "Other",
        "Overall",
    ];

    /// The fixture: the mock-time queue, the preferences and the histograms.
    struct Fixture {
        queue: TaskQueue,
        prefs: Rc<PrefService>,
        histograms: Histograms,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                prefs: make_prefs(),
                histograms: Histograms::default(),
            }
        }

        fn create(&self) -> ArcMetricsAnr {
            ArcMetricsAnr::new(
                self.queue.clone(),
                Rc::clone(&self.prefs),
                self.histograms.clone(),
            )
        }

        fn fast_forward_by(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }

        /// The samples of the start-period histogram, as a total.
        fn start_period_sum(&self) -> i64 {
            self.histograms.samples(START_PERIOD_HISTOGRAM).iter().sum()
        }
    }

    /// The (app type, ANR type) pairs of `Arc.Anr.<app type>` with their counts,
    /// keyed as "app/type".
    fn anr_counts(histograms: &Histograms) -> std::collections::BTreeMap<String, usize> {
        let mut current = std::collections::BTreeMap::new();
        for app_type in APP_TYPES {
            for sample in histograms.samples(&format!("Arc.Anr.{app_type}")) {
                let key = format!("{app_type}/{sample}");
                current.insert(
                    key.clone(),
                    histograms.count(&format!("Arc.Anr.{app_type}"), sample),
                );
            }
        }
        current
    }

    fn key(app_type: &str, anr_type: AnrType) -> String {
        format!("{app_type}/{}", anr_type.0)
    }

    #[test]
    fn basic() {
        let fixture = Fixture::new();
        let anrs = fixture.create();
        let mut expectation = std::collections::BTreeMap::new();

        anrs.report(Anr::new(AnrType::UNKNOWN, AnrSource::OTHER));
        expectation.insert(key("Overall", AnrType::UNKNOWN), 1);
        expectation.insert(key("Other", AnrType::UNKNOWN), 1);
        assert_eq!(expectation, anr_counts(&fixture.histograms));

        anrs.report(Anr::new(AnrType::INPUT, AnrSource::SYSTEM_SERVER));
        expectation.insert(key("Overall", AnrType::INPUT), 1);
        expectation.insert(key("SystemServer", AnrType::INPUT), 1);
        assert_eq!(expectation, anr_counts(&fixture.histograms));

        anrs.report(Anr::new(
            AnrType::FOREGROUND_SERVICE,
            AnrSource::SYSTEM_SERVER,
        ));
        expectation.insert(key("Overall", AnrType::FOREGROUND_SERVICE), 1);
        expectation.insert(key("SystemServer", AnrType::FOREGROUND_SERVICE), 1);
        assert_eq!(expectation, anr_counts(&fixture.histograms));

        anrs.report(Anr::new(
            AnrType::BACKGROUND_SERVICE,
            AnrSource::SYSTEM_SERVER,
        ));
        expectation.insert(key("Overall", AnrType::BACKGROUND_SERVICE), 1);
        expectation.insert(key("SystemServer", AnrType::BACKGROUND_SERVICE), 1);
        assert_eq!(expectation, anr_counts(&fixture.histograms));

        anrs.report(Anr::new(AnrType::BROADCAST, AnrSource::GMS_CORE));
        expectation.insert(key("Overall", AnrType::BROADCAST), 1);
        expectation.insert(key("GmsCore", AnrType::BROADCAST), 1);
        assert_eq!(expectation, anr_counts(&fixture.histograms));

        anrs.report(Anr::new(AnrType::CONTENT_PROVIDER, AnrSource::PLAY_STORE));
        expectation.insert(key("Overall", AnrType::CONTENT_PROVIDER), 1);
        expectation.insert(key("PlayStore", AnrType::CONTENT_PROVIDER), 1);
        assert_eq!(expectation, anr_counts(&fixture.histograms));

        anrs.report(Anr::new(AnrType::APP_REQUESTED, AnrSource::FIRST_PARTY));
        expectation.insert(key("Overall", AnrType::APP_REQUESTED), 1);
        expectation.insert(key("FirstParty", AnrType::APP_REQUESTED), 1);
        assert_eq!(expectation, anr_counts(&fixture.histograms));

        anrs.report(Anr::new(AnrType::INPUT, AnrSource::ARC_OTHER));
        expectation.insert(key("Overall", AnrType::INPUT), 2);
        expectation.insert(key("ArcOther", AnrType::INPUT), 1);
        assert_eq!(expectation, anr_counts(&fixture.histograms));

        anrs.report(Anr::new(
            AnrType::FOREGROUND_SERVICE,
            AnrSource::ARC_APP_LAUNCHER,
        ));
        expectation.insert(key("Overall", AnrType::FOREGROUND_SERVICE), 2);
        expectation.insert(key("ArcAppLauncher", AnrType::FOREGROUND_SERVICE), 1);
        assert_eq!(expectation, anr_counts(&fixture.histograms));
    }

    #[test]
    fn unknown_source_is_recorded_as_other() {
        let fixture = Fixture::new();
        let anrs = fixture.create();
        anrs.report(Anr::new(AnrType::PROCESS, AnrSource(99)));
        assert_eq!(vec![6], fixture.histograms.samples("Arc.Anr.Other"));
    }

    #[test]
    fn short_session_on_start() {
        let fixture = Fixture::new();
        let mut anrs = Some(Box::new(fixture.create()));
        if let Some(anrs) = anrs.as_mut() {
            anrs.report(Anr::new(AnrType::UNKNOWN, AnrSource::OTHER));
        }

        // A session shorter than 2 minutes is discarded, and the ANR count is
        // not reported on restart.
        fixture.fast_forward_by(TimeDelta::from_secs(119));
        // The explicit reset keeps the order of the destructor and constructor.
        drop(anrs.take());
        anrs = Some(Box::new(fixture.create()));
        assert_eq!(0, fixture.histograms.samples(START_PERIOD_HISTOGRAM).len());
        assert_eq!(0, fixture.start_period_sum());

        if let Some(anrs) = anrs.as_mut() {
            anrs.report(Anr::new(AnrType::UNKNOWN, AnrSource::OTHER));
        }

        // Shorter than 10 minutes but longer than 2 minutes. The ANR count is
        // reported on restart.
        fixture.fast_forward_by(TimeDelta::from_minutes(9));
        assert_eq!(0, fixture.histograms.samples(START_PERIOD_HISTOGRAM).len());
        assert_eq!(0, fixture.start_period_sum());
        drop(anrs.take());
        // The ANR count is updated in the destructor, because the session was
        // longer than 2 minutes.
        assert_eq!(1, fixture.start_period_sum());
        anrs = Some(Box::new(fixture.create()));
        assert_eq!(1, fixture.histograms.samples(START_PERIOD_HISTOGRAM).len());
        assert_eq!(1, fixture.start_period_sum());

        // The count is not reported twice. After 10 minutes, one more ANR count
        // of 0 is reported.
        fixture.fast_forward_by(TimeDelta::from_minutes(10));
        assert_eq!(2, fixture.histograms.samples(START_PERIOD_HISTOGRAM).len());
        assert_eq!(1, fixture.start_period_sum());
        drop(anrs.take());
        assert_eq!(1, fixture.start_period_sum());
        anrs = Some(Box::new(fixture.create()));
        assert_eq!(2, fixture.histograms.samples(START_PERIOD_HISTOGRAM).len());
        assert_eq!(1, fixture.start_period_sum());
        drop(anrs);
    }

    #[test]
    fn for_period() {
        let fixture = Fixture::new();
        let mut anrs = Some(Box::new(fixture.create()));
        let period = |name: &str| fixture.histograms.samples(name);
        if let Some(anrs) = anrs.as_ref() {
            anrs.report(Anr::new(AnrType::UNKNOWN, AnrSource::OTHER));
            anrs.report(Anr::new(
                AnrType::FOREGROUND_SERVICE,
                AnrSource::ARC_APP_LAUNCHER,
            ));
        }
        fixture.fast_forward_by(TimeDelta::from_minutes(5));
        assert_eq!(0, period(START_PERIOD_HISTOGRAM).len());
        fixture.fast_forward_by(TimeDelta::from_minutes(5));
        // The 10 minute start period has elapsed, so the start period is ready.
        assert_eq!(1, period(START_PERIOD_HISTOGRAM).len());
        assert_eq!(2, fixture.start_period_sum());
        assert_eq!(0, period(REGULAR_PERIOD_HISTOGRAM).len());

        if let Some(anrs) = anrs.as_ref() {
            anrs.report(Anr::new(AnrType::INPUT, AnrSource::ARC_OTHER));
        }
        let forward_count_per_update = 4 * 60 / 5;
        // Forward to 5 minutes before the 4 hour interval. 10 minutes have
        // already elapsed.
        for _ in 0..(forward_count_per_update - 2 - 1) {
            fixture.fast_forward_by(TimeDelta::from_minutes(5));
        }
        assert_eq!(0, period(REGULAR_PERIOD_HISTOGRAM).len());
        fixture.fast_forward_by(TimeDelta::from_minutes(5));
        // One hour has elapsed after the start period, so the regular period is
        // ready.
        assert_eq!(1, period(REGULAR_PERIOD_HISTOGRAM).len());
        assert_eq!(3, period(REGULAR_PERIOD_HISTOGRAM).iter().sum::<i64>());

        // One more 4 hour period has elapsed. An ANR rate of 0 is added for this
        // period.
        for _ in 0..forward_count_per_update {
            fixture.fast_forward_by(TimeDelta::from_minutes(5));
        }
        assert_eq!(2, period(REGULAR_PERIOD_HISTOGRAM).len());
        assert_eq!(3, period(REGULAR_PERIOD_HISTOGRAM).iter().sum::<i64>());

        if let Some(anrs) = anrs.as_ref() {
            anrs.report(Anr::new(AnrType::CONTENT_PROVIDER, AnrSource::PLAY_STORE));
        }
        assert_eq!(2, period(REGULAR_PERIOD_HISTOGRAM).len());
        for _ in 0..forward_count_per_update {
            fixture.fast_forward_by(TimeDelta::from_minutes(5));
        }
        assert_eq!(3, period(REGULAR_PERIOD_HISTOGRAM).len());
        assert_eq!(4, period(REGULAR_PERIOD_HISTOGRAM).iter().sum::<i64>());

        // Stop ARC and wait. No more updates are expected.
        drop(anrs.take());
        for _ in 0..forward_count_per_update {
            fixture.fast_forward_by(TimeDelta::from_minutes(5));
        }
        assert_eq!(3, period(REGULAR_PERIOD_HISTOGRAM).len());
        drop(anrs);
    }

    #[test]
    fn suffixed_uma_recording() {
        let fixture = Fixture::new();
        let mut anrs = fixture.create();
        anrs.report(Anr::new(AnrType::UNKNOWN, AnrSource::OTHER));
        anrs.set_uma_suffix(".FirstBootAfterUpdate");
        anrs.report(Anr::new(
            AnrType::FOREGROUND_SERVICE,
            AnrSource::ARC_APP_LAUNCHER,
        ));
        fixture.fast_forward_by(TimeDelta::from_minutes(10));
        assert_eq!(2, fixture.start_period_sum());
        let suffixed: i64 = fixture
            .histograms
            .samples("Arc.Anr.First10MinutesAfterStart.FirstBootAfterUpdate")
            .iter()
            .sum();
        assert_eq!(2, suffixed);
        fixture.fast_forward_by(TimeDelta::from_hours(4));
        let regular: i64 = fixture
            .histograms
            .samples(REGULAR_PERIOD_HISTOGRAM)
            .iter()
            .sum();
        assert_eq!(2, regular);
        let regular_suffixed: i64 = fixture
            .histograms
            .samples("Arc.Anr.Per4Hours.FirstBootAfterUpdate")
            .iter()
            .sum();
        assert_eq!(2, regular_suffixed);
    }
}
