// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test fakes of the metrics reporting classes, compiled only for tests. Port of
//! `chromeos/ash/components/metrics_reporting/fakes/`, for the classes that the
//! ported tests use.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use crate::metric_report_queue::{EnableSetting, MetricReportQueue, ReportingContext};
use chromeos_ash_s6::sampler::Sampler;
use chromeos_ash_s7::reporting_settings::ReportingSettings;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::task::TaskQueue;
use chromium_base::value::List;
use chromium_proto::components::reporting::proto::synced::metric_data::{
    MetricData, MetricData_MetricTypeOneof,
};
use chromium_proto::components::reporting::proto::synced::record_constants::{
    Destination, Priority,
};
use chromium_proto::wire::Message;
use components_reporting_s1::status::{error, Status};
use components_reporting_s2::report_queue::{
    AttachActualQueueCallback, EnqueueCallback, FlushCallback, RecordProducer, ReportQueue,
};

/// `reporting::test::FakeReportingSettings`. Values are set with the `set_*`
/// methods, and the observers run when a value is set.
///
/// Every value is trusted. List settings are not stored, so `get_list` always
/// returns false, and no ported test reads a list.
#[derive(Default)]
pub struct FakeReportingSettings {
    observers: RefCell<BTreeMap<String, Rc<CallbackList<()>>>>,
    ints: RefCell<BTreeMap<String, i32>>,
    reporting_enabled: RefCell<BTreeMap<String, bool>>,
}

impl FakeReportingSettings {
    fn notify(&self, path: &str) {
        // The list is cloned out first, since an observer may set a value.
        let list = self.observers.borrow().get(path).map(Rc::clone);
        if let Some(list) = list {
            list.notify(&());
        }
    }

    /// `SetInteger`: sets the value and runs the observers of the path.
    pub fn set_integer(&self, path: &str, value: i32) {
        self.ints.borrow_mut().insert(path.to_owned(), value);
        self.notify(path);
    }

    /// `SetReportingEnabled`: sets the value and runs the observers of the path.
    pub fn set_reporting_enabled(&self, path: &str, value: bool) {
        self.reporting_enabled
            .borrow_mut()
            .insert(path.to_owned(), value);
        self.notify(path);
    }
}

impl ReportingSettings for FakeReportingSettings {
    fn add_settings_observer(&self, path: &str, callback: Box<dyn Fn()>) -> Subscription {
        let list = Rc::clone(
            self.observers
                .borrow_mut()
                .entry(path.to_owned())
                .or_insert_with(|| Rc::new(CallbackList::default())),
        );
        list.add(move |_| callback())
    }

    fn prepare_trusted_values(&self, _callback: Box<dyn FnOnce()>) -> bool {
        true
    }

    fn get_boolean(&self, _path: &str, _out_value: &mut bool) -> bool {
        false
    }

    fn get_integer(&self, path: &str, out_value: &mut i32) -> bool {
        match self.ints.borrow().get(path) {
            Some(value) => {
                *out_value = *value;
                true
            }
            None => false,
        }
    }

    fn get_list<'a>(&'a self, _path: &str, _out_value: &mut Option<&'a List>) -> bool {
        false
    }

    fn get_reporting_enabled(&self, path: &str, out_value: &mut bool) -> bool {
        match self.reporting_enabled.borrow().get(path) {
            Some(value) => {
                *out_value = *value;
                true
            }
            None => false,
        }
    }
}

/// `reporting::test::FakeSampler`. Each collection counts one call and gives the
/// metric data that was set, at once.
#[derive(Default)]
pub struct FakeSampler {
    metric_data: Option<MetricData>,
    num_calls: usize,
}

impl FakeSampler {
    /// `SetMetricData`: the data that the next collections give.
    pub fn set_metric_data(&mut self, metric_data: Option<MetricData>) {
        self.metric_data = metric_data;
    }

    /// `GetNumCollectCalls`.
    pub fn num_collect_calls(&self) -> usize {
        self.num_calls
    }
}

impl Sampler for FakeSampler {
    fn maybe_collect(&mut self, callback: Box<dyn FnOnce(Option<MetricData>)>) {
        self.num_calls += 1;
        callback(self.metric_data.clone());
    }
}

/// What a [`FakeReportQueue`] received.
#[derive(Default)]
pub struct ReportLog {
    /// The records, decoded, in the order they were added.
    pub reported: VecDeque<MetricData>,
    /// The priority of each record added.
    pub priorities: Vec<Priority>,
    /// The priority of each flush.
    pub flushes: Vec<Priority>,
}

/// The parts of a [`FakeReportQueue`] that the test keeps.
pub struct ReportHandle {
    /// What the queue received.
    pub log: Rc<RefCell<ReportLog>>,
    /// The histograms of the queue. Clones share the samples.
    pub histograms: Histograms,
}

/// A report queue that keeps the records in memory. Each record is serialized, as
/// the real queue does, and decoded again when it is added.
pub struct FakeReportQueue {
    histograms: Histograms,
    destination: Destination,
    log: Rc<RefCell<ReportLog>>,
}

/// Returns a report queue for `destination`, and the handle to read it.
pub fn fake_report_queue(destination: Destination) -> (Box<dyn ReportQueue>, ReportHandle) {
    let histograms = Histograms::default();
    let log = Rc::new(RefCell::new(ReportLog::default()));
    let handle = ReportHandle {
        log: Rc::clone(&log),
        histograms: histograms.clone(),
    };
    let queue = FakeReportQueue {
        histograms,
        destination,
        log,
    };
    (Box::new(queue), handle)
}

impl ReportQueue for FakeReportQueue {
    fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    fn flush(&mut self, priority: Priority, _callback: FlushCallback) {
        self.log.borrow_mut().flushes.push(priority);
    }

    fn prepare_to_attach_actual_queue(&self) -> AttachActualQueueCallback {
        panic!("the fake report queue is never speculative");
    }

    fn get_destination(&self) -> Destination {
        self.destination
    }

    fn add_produced_record(
        &self,
        record_producer: RecordProducer,
        priority: Priority,
        callback: EnqueueCallback,
    ) {
        let status = match record_producer() {
            Ok(bytes) => match MetricData::decode(&bytes) {
                Ok(metric_data) => {
                    let mut log = self.log.borrow_mut();
                    log.reported.push_back(metric_data);
                    log.priorities.push(priority);
                    Status::new(error::OK, "")
                }
                Err(_) => Status::new(error::INVALID_ARGUMENT, "not a metric data record"),
            },
            Err(error) => error.into_status(),
        };
        callback(status);
    }
}

/// Returns a record with telemetry data.
pub fn telemetry_data_record() -> MetricData {
    MetricData {
        metric_type: Some(MetricData_MetricTypeOneof::TelemetryData(Default::default())),
        ..Default::default()
    }
}

/// Returns a record with info data.
pub fn info_data_record() -> MetricData {
    MetricData {
        metric_type: Some(MetricData_MetricTypeOneof::InfoData(Default::default())),
        ..Default::default()
    }
}

/// Returns a record with event data only.
pub fn event_data_record() -> MetricData {
    MetricData {
        event_data: Some(Default::default()),
        ..Default::default()
    }
}

/// The setting path that the collector tests use.
pub const ENABLE_SETTING_PATH: &str = "enable_path";

/// The setting that turns a collector on or off, at [`ENABLE_SETTING_PATH`].
pub fn enable(default_value: bool) -> EnableSetting<'static> {
    EnableSetting {
        path: ENABLE_SETTING_PATH,
        default_value,
    }
}

/// An enqueue callback that sets the returned flag when it runs.
pub fn flag_callback() -> (EnqueueCallback, Rc<Cell<bool>>) {
    let flag = Rc::new(Cell::new(false));
    let setter = Rc::clone(&flag);
    (Box::new(move |_status| setter.set(true)), flag)
}

/// The fixture of the collector tests: a task queue, the settings, a sampler, and
/// a report queue with the handle to read it.
pub struct CollectorEnv {
    /// The task queue of the collectors, which moves the fake time.
    pub queue: TaskQueue,
    /// The reporting settings.
    pub settings: Rc<FakeReportingSettings>,
    /// The sampler that gives the data.
    pub sampler: Rc<RefCell<FakeSampler>>,
    /// What the report queue received.
    pub log: Rc<RefCell<ReportLog>>,
    /// The histograms of the report queue.
    pub histograms: Histograms,
    /// The metric report queue of the collectors, with the priority `IMMEDIATE`.
    pub metric_report_queue: Rc<MetricReportQueue>,
    /// The context of the collectors.
    pub ctx: ReportingContext,
}

impl CollectorEnv {
    /// Creates the fixture, with a report queue for the undefined destination.
    pub fn new() -> Self {
        let queue = TaskQueue::default();
        let settings = Rc::new(FakeReportingSettings::default());
        let (report, handle) = fake_report_queue(Destination::UNDEFINED_DESTINATION);
        let ctx = ReportingContext {
            queue: queue.clone(),
            features: Rc::new(FeatureList::default()),
            settings: Rc::clone(&settings) as Rc<dyn ReportingSettings>,
        };
        Self {
            queue,
            settings,
            sampler: Rc::new(RefCell::new(FakeSampler::default())),
            log: handle.log,
            histograms: handle.histograms,
            metric_report_queue: Rc::new(MetricReportQueue::new(report, Priority::IMMEDIATE)),
            ctx,
        }
    }

    /// `GetMetricDataReported()`: the first record that was reported and not yet
    /// taken.
    pub fn take_reported(&self) -> MetricData {
        self.log
            .borrow_mut()
            .reported
            .pop_front()
            .expect("a record was reported")
    }

    /// `IsEmpty()` of the report queue.
    pub fn reported_is_empty(&self) -> bool {
        self.log.borrow().reported.is_empty()
    }

    /// `GetNumCollectCalls()` of the sampler.
    pub fn collect_calls(&self) -> usize {
        self.sampler.borrow().num_collect_calls()
    }
}
