// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/metrics_reporter/metrics_reporter.{h,cc}`.
//!
//! A WebUI utility that measures the time between marks. The Mojo interfaces
//! `metrics_reporter.mojom` are not in `chromium-mojom`, so the two sides are
//! ported as traits:
//!
//! - [`PageMetrics`] is the page's side, which the reporter calls (`OnGetMark`,
//!   `OnClearMark`).
//! - [`PageMetricsHost`] is the reporter's side, which the page calls. The
//!   reporter implements it.
//!
//! The Mojo pipe to the page is modeled as follows. Calls made before the page
//! exists wait in order, and are delivered when the page is set, as a pipe
//! does. Calls to a page that has been dropped are dropped, as on a closed pipe.
//! The page is held as a `Weak`, so the reporter does not keep it alive.
//! `BindInterface` binds the host receiver to a small target that holds a
//! `Weak` reference to the reporter, so that the reporter does not own its own
//! receiver.
//!
//! Tracing (`TRACE_EVENT_BEGIN` and `TRACE_EVENT_END` in
//! `OnUmaReportLongTimeSpan`) is not ported.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_mojom::bindings::{PendingReceiver, Receiver};

/// `MeasureCallback`: receives the duration between two marks.
pub type MeasureCallback = Box<dyn FnOnce(TimeDelta)>;
/// `HasMarkCallback`: receives whether the mark exists.
pub type HasMarkCallback = Box<dyn FnOnce(bool)>;
/// `OnGetMarkCallback`: receives the time of the mark since the origin, if the
/// mark exists.
pub type OnGetMarkCallback = Box<dyn FnOnce(Option<TimeDelta>)>;

/// The page's side of `metrics_reporter.mojom`: calls that the reporter makes.
pub trait PageMetrics {
    fn on_get_mark(&self, name: &str, callback: OnGetMarkCallback);
    fn on_clear_mark(&self, name: &str);
}

/// The reporter's side of `metrics_reporter.mojom`: calls that the page makes.
pub trait PageMetricsHost {
    /// `OnPageRemoteCreated()`: sets the page that the reporter calls.
    fn on_page_remote_created(&self, page: Rc<dyn PageMetrics>);
    fn on_get_mark(&self, name: &str, callback: OnGetMarkCallback);
    fn on_clear_mark(&self, name: &str);
    fn on_uma_report_time(&self, name: &str, time: TimeDelta);
    fn on_uma_report_long_time_span(&self, name: &str, start: TimeTicks, end: TimeTicks);
}

/// The UMA functions that the reporter calls.
pub trait UmaRecorder {
    /// `base::UmaHistogramTimes`.
    fn uma_histogram_times(&self, name: &str, time: TimeDelta);
    /// `base::UmaHistogramLongTimes100`.
    fn uma_histogram_long_times_100(&self, name: &str, time: TimeDelta);
}

/// The construction arguments of a histogram: minimum, maximum and bucket count.
pub type ConstructionArguments = (i64, i64, u32);

/// A [`UmaRecorder`] that keeps the samples, in milliseconds, and the
/// construction arguments of each histogram, as `HistogramTester` and
/// `StatisticsRecorder` show them.
#[derive(Clone, Debug, Default)]
pub struct RecordingUma {
    histograms: Histograms,
    constructions: Rc<RefCell<BTreeMap<String, ConstructionArguments>>>,
}

impl RecordingUma {
    /// The samples of the histograms.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// The construction arguments of `name`, set when it was first recorded.
    pub fn construction_arguments(&self, name: &str) -> Option<ConstructionArguments> {
        self.constructions.borrow().get(name).copied()
    }

    fn record(&self, name: &str, arguments: ConstructionArguments, time: TimeDelta) {
        self.constructions
            .borrow_mut()
            .entry(name.to_owned())
            .or_insert(arguments);
        self.histograms.record(name, time.in_millis());
    }
}

impl UmaRecorder for RecordingUma {
    fn uma_histogram_times(&self, name: &str, time: TimeDelta) {
        // `UmaHistogramTimes`: 1 ms to 10 s, in 50 buckets.
        self.record(name, (1, 10_000, 50), time);
    }

    fn uma_histogram_long_times_100(&self, name: &str, time: TimeDelta) {
        // `UmaHistogramLongTimes100`: 1 ms to 1 hour, in 100 buckets.
        self.record(name, (1, 3_600_000, 100), time);
    }
}

/// A call to the page that waits for the page to be set.
enum WaitingCall {
    GetMark(String, OnGetMarkCallback),
    ClearMark(String),
}

#[derive(Default)]
struct Inner {
    marks: BTreeMap<String, TimeTicks>,
    /// The page, once it is set. Calls wait until then.
    page: Option<Weak<dyn PageMetrics>>,
    waiting: Vec<WaitingCall>,
}

/// Receives the calls of the page, for the receiver that
/// [`MetricsReporter::bind_interface`] binds. It holds a `Weak` reference, so
/// that the reporter does not own the receiver that owns it.
struct HostTarget {
    reporter: Weak<MetricsReporter>,
}

impl PageMetricsHost for HostTarget {
    fn on_page_remote_created(&self, page: Rc<dyn PageMetrics>) {
        if let Some(reporter) = self.reporter.upgrade() {
            reporter.on_page_remote_created(page);
        }
    }

    fn on_get_mark(&self, name: &str, callback: OnGetMarkCallback) {
        if let Some(reporter) = self.reporter.upgrade() {
            reporter.on_get_mark(name, callback);
        }
    }

    fn on_clear_mark(&self, name: &str) {
        if let Some(reporter) = self.reporter.upgrade() {
            reporter.on_clear_mark(name);
        }
    }

    fn on_uma_report_time(&self, name: &str, time: TimeDelta) {
        if let Some(reporter) = self.reporter.upgrade() {
            reporter.on_uma_report_time(name, time);
        }
    }

    fn on_uma_report_long_time_span(&self, name: &str, start: TimeTicks, end: TimeTicks) {
        if let Some(reporter) = self.reporter.upgrade() {
            reporter.on_uma_report_long_time_span(name, start, end);
        }
    }
}

/// A WebUI utility that measures time between marks. It is shared, as the
/// receiver of [`Self::bind_interface`] holds a `Weak` reference to it.
pub struct MetricsReporter {
    clock: Rc<dyn Clock>,
    uma: Rc<dyn UmaRecorder>,
    self_weak: Weak<MetricsReporter>,
    inner: RefCell<Inner>,
    host: RefCell<Option<Receiver<dyn PageMetricsHost>>>,
}

impl MetricsReporter {
    /// Makes a reporter. `clock` gives `TimeTicks::Now()`, and `uma` records
    /// the durations.
    pub fn new(clock: Rc<dyn Clock>, uma: Rc<dyn UmaRecorder>) -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            clock,
            uma,
            self_weak: self_weak.clone(),
            inner: RefCell::new(Inner::default()),
            host: RefCell::new(None),
        })
    }

    /// `Mark(name)`: marks the time now.
    pub fn mark(&self, name: &str) {
        self.mark_at_time(name, self.clock.now_ticks());
    }

    /// `Mark(name, time)`.
    pub fn mark_at_time(&self, name: &str, time: TimeTicks) {
        self.inner.borrow_mut().marks.insert(name.to_owned(), time);
    }

    /// `Measure(start_mark, callback)`: the time from `start_mark` to now.
    pub fn measure(&self, start_mark: &str, callback: MeasureCallback) {
        self.measure_internal(start_mark, None, callback);
    }

    /// `Measure(start_mark, end_mark, callback)`. The C++ inserts `end_mark`
    /// with a null time if it is missing, and this does the same.
    pub fn measure_between_marks(
        &self,
        start_mark: &str,
        end_mark: &str,
        callback: MeasureCallback,
    ) {
        self.measure_internal(start_mark, Some(end_mark), callback);
    }

    /// `Measure(start_mark, end_time, callback)`.
    pub fn measure_until(&self, start_mark: &str, end_time: TimeTicks, callback: MeasureCallback) {
        self.measure_to_time(start_mark, end_time, callback);
    }

    /// `HasMark(name, callback)`: checks the local marks, then the page.
    pub fn has_mark(&self, name: &str, callback: HasMarkCallback) {
        if self.inner.borrow().marks.contains_key(name) {
            callback(true);
            return;
        }
        self.send_get_mark(
            name,
            Box::new(move |time: Option<TimeDelta>| callback(time.is_some())),
        );
    }

    /// `HasLocalMark(name)`: checks only the local marks.
    pub fn has_local_mark(&self, name: &str) -> bool {
        self.inner.borrow().marks.contains_key(name)
    }

    /// `ClearMark(name)`: clears the local mark, and the mark of the page.
    pub fn clear_mark(&self, name: &str) {
        self.inner.borrow_mut().marks.remove(name);
        self.send_clear_mark(name);
    }

    /// `BindInterface(receiver)`: binds the page's calls to this reporter.
    pub fn bind_interface(&self, receiver: PendingReceiver<dyn PageMetricsHost>) {
        // Unbinds the previous receiver first, as `host_.reset()` does.
        let previous = self.host.borrow_mut().take();
        drop(previous);
        let target: Rc<dyn PageMetricsHost> = Rc::new(HostTarget {
            reporter: self.self_weak.clone(),
        });
        let host = receiver.bind(target);
        *self.host.borrow_mut() = Some(host);
    }

    fn measure_internal(
        &self,
        start_mark: &str,
        end_mark: Option<&str>,
        callback: MeasureCallback,
    ) {
        let end_time = match end_mark {
            // `marks_[*end_mark]` inserts a null time when the mark is missing.
            Some(end_mark) => *self
                .inner
                .borrow_mut()
                .marks
                .entry(end_mark.to_owned())
                .or_default(),
            None => self.clock.now_ticks(),
        };
        self.measure_to_time(start_mark, end_time, callback);
    }

    fn measure_to_time(&self, start_mark: &str, end_time: TimeTicks, callback: MeasureCallback) {
        let local_start = self.inner.borrow().marks.get(start_mark).copied();
        if let Some(start_time) = local_start {
            callback(end_time - start_time);
            return;
        }

        self.send_get_mark(
            start_mark,
            Box::new(move |start_time_since_epoch: Option<TimeDelta>| {
                // A missing mark drops the callback, so that no duration is
                // recorded for it. The C++ logs a warning here.
                let Some(start_time_since_epoch) = start_time_since_epoch else {
                    return;
                };
                let start_time = TimeTicks::from_origin(start_time_since_epoch);
                callback(end_time - start_time);
            }),
        );
    }

    /// Calls `OnGetMark` on the page, or waits for the page.
    fn send_get_mark(&self, name: &str, callback: OnGetMarkCallback) {
        let page = self.inner.borrow().page.as_ref().and_then(Weak::upgrade);
        match page {
            Some(page) => page.on_get_mark(name, callback),
            None => {
                let mut inner = self.inner.borrow_mut();
                if inner.page.is_none() {
                    inner
                        .waiting
                        .push(WaitingCall::GetMark(name.to_owned(), callback));
                }
                // A page that is set but dropped: the pipe is closed, and the
                // call is dropped with its callback.
            }
        }
    }

    /// Calls `OnClearMark` on the page, or waits for the page.
    fn send_clear_mark(&self, name: &str) {
        let page = self.inner.borrow().page.as_ref().and_then(Weak::upgrade);
        match page {
            Some(page) => page.on_clear_mark(name),
            None => {
                let mut inner = self.inner.borrow_mut();
                if inner.page.is_none() {
                    inner.waiting.push(WaitingCall::ClearMark(name.to_owned()));
                }
            }
        }
    }
}

impl PageMetricsHost for MetricsReporter {
    fn on_page_remote_created(&self, page: Rc<dyn PageMetrics>) {
        // The C++ fuses the pipes for the first page, and binds a new remote for
        // a later one. Both end in the same state: the page gets the calls that
        // waited, in their order, and then the calls that come later.
        let waiting = {
            let mut inner = self.inner.borrow_mut();
            inner.page = Some(Rc::downgrade(&page));
            std::mem::take(&mut inner.waiting)
        };
        for call in waiting {
            match call {
                WaitingCall::GetMark(name, callback) => page.on_get_mark(&name, callback),
                WaitingCall::ClearMark(name) => page.on_clear_mark(&name),
            }
        }
    }

    fn on_get_mark(&self, name: &str, callback: OnGetMarkCallback) {
        let time = self
            .inner
            .borrow()
            .marks
            .get(name)
            .map(|mark| mark.since_origin());
        callback(time);
    }

    fn on_clear_mark(&self, name: &str) {
        self.inner.borrow_mut().marks.remove(name);
    }

    fn on_uma_report_time(&self, name: &str, time: TimeDelta) {
        self.uma.uma_histogram_times(name, time);
    }

    fn on_uma_report_long_time_span(&self, name: &str, start: TimeTicks, end: TimeTicks) {
        // The page reports both times, so drop spans that cannot be real. `end`
        // can be up to a frame in the future, since some platforms report the
        // next vsync as a frame's presentation time.
        if start.is_null() || end < start {
            return;
        }
        let time = end - start;
        self.uma.uma_histogram_long_times_100(name, time);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::task::{RunLoop, TaskQueue};
    use chromium_base::time::{Clock, TimeDelta, TimeTicks};

    use super::{
        HasMarkCallback, MeasureCallback, MetricsReporter, OnGetMarkCallback, PageMetrics,
        PageMetricsHost, RecordingUma,
    };

    const K_HISTOGRAM: &str = "TestHistogram";

    /// The page that the test sets. Each expected call is checked, in any order
    /// for the different names, as gmock does with `EXPECT_CALL`. A call without
    /// an expectation fails, as with `StrictMock`.
    #[derive(Default)]
    struct MockPageMetrics {
        get_mark: RefCell<Vec<(String, Option<TimeDelta>)>>,
        clear_mark: RefCell<Vec<String>>,
    }

    impl MockPageMetrics {
        fn expect_get_mark(&self, name: &str, reply: Option<TimeDelta>) {
            self.get_mark.borrow_mut().push((name.to_owned(), reply));
        }

        fn expect_clear_mark(&self, name: &str) {
            self.clear_mark.borrow_mut().push(name.to_owned());
        }
    }

    impl PageMetrics for MockPageMetrics {
        fn on_get_mark(&self, name: &str, callback: OnGetMarkCallback) {
            let position = self
                .get_mark
                .borrow()
                .iter()
                .position(|(expected, _)| expected == name);
            let Some(position) = position else {
                panic!("unexpected OnGetMark(\"{name}\")");
            };
            let (_, reply) = self.get_mark.borrow_mut().remove(position);
            callback(reply);
        }

        fn on_clear_mark(&self, name: &str) {
            let position = self
                .clear_mark
                .borrow()
                .iter()
                .position(|expected| expected == name);
            let Some(position) = position else {
                panic!("unexpected OnClearMark(\"{name}\")");
            };
            self.clear_mark.borrow_mut().remove(position);
        }
    }

    impl Drop for MockPageMetrics {
        fn drop(&mut self) {
            if !std::thread::panicking() {
                assert!(
                    self.get_mark.borrow().is_empty(),
                    "expected OnGetMark calls were not made: {:?}",
                    self.get_mark.borrow()
                );
                assert!(
                    self.clear_mark.borrow().is_empty(),
                    "expected OnClearMark calls were not made: {:?}",
                    self.clear_mark.borrow()
                );
            }
        }
    }

    /// Runs `quit` when it is dropped, as a `ScopedClosureRunner` does.
    struct QuitOnDrop(Box<dyn Fn()>);

    impl Drop for QuitOnDrop {
        fn drop(&mut self) {
            (self.0)();
        }
    }

    /// `TestGetMarkCallback`: checks the time of the mark, if it exists.
    fn test_get_mark_callback(expected_time: Option<TimeTicks>) -> OnGetMarkCallback {
        Box::new(move |time: Option<TimeDelta>| {
            assert_eq!(expected_time.is_some(), time.is_some());
            if let Some(time) = time {
                assert_eq!(Some(time), expected_time.map(|t| t.since_origin()));
            }
        })
    }

    /// `TestHasMarkCallback`.
    fn test_has_mark_callback(expected_has_mark: bool) -> HasMarkCallback {
        Box::new(move |has_mark: bool| assert_eq!(expected_has_mark, has_mark))
    }

    /// `TestMeasureCallback`: checks that the duration is one second.
    fn test_measure_callback() -> MeasureCallback {
        Box::new(|duration: TimeDelta| assert_eq!(duration, TimeDelta::from_secs(1)))
    }

    struct Fixture {
        queue: TaskQueue,
        uma: RecordingUma,
        page_metrics: Rc<MockPageMetrics>,
        reporter: Rc<MetricsReporter>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let uma = RecordingUma::default();
            let reporter = MetricsReporter::new(Rc::new(queue.clone()), Rc::new(uma.clone()));
            let page_metrics = Rc::new(MockPageMetrics::default());
            reporter.on_page_remote_created(page_metrics.clone());
            Self {
                queue,
                uma,
                page_metrics,
                reporter,
            }
        }

        fn now(&self) -> TimeTicks {
            self.queue.now_ticks()
        }
    }

    // Should be able to reply OnGetMarks().
    #[test]
    fn on_get_mark() {
        let fixture = Fixture::new();
        let reporter = &fixture.reporter;

        let mark1 = fixture.now();
        reporter.mark("mark1");
        fixture.queue.fast_forward_by(TimeDelta::from_secs(1));
        let mark2 = fixture.now();
        reporter.mark("mark2");

        reporter.on_get_mark("mark1", test_get_mark_callback(Some(mark1)));
        reporter.on_get_mark("mark2", test_get_mark_callback(Some(mark2)));
    }

    // New marks should overrides old marks of same name.
    #[test]
    fn overrides_marks() {
        let fixture = Fixture::new();
        let reporter = &fixture.reporter;
        reporter.mark("mark-no-override");
        reporter.mark("mark-override");
        let old_mark = fixture.now();
        // Overrides an existing mark.
        fixture.queue.fast_forward_by(TimeDelta::from_secs(1));
        let new_mark = fixture.now();
        reporter.mark("mark-override");
        reporter.on_get_mark("mark-override", test_get_mark_callback(Some(new_mark)));
        reporter.on_get_mark("mark-no-override", test_get_mark_callback(Some(old_mark)));
    }

    // HasMark() should check both local and remote marks.
    #[test]
    fn has_mark() {
        let fixture = Fixture::new();
        let reporter = &fixture.reporter;
        fixture.page_metrics.expect_get_mark("nothing", None);
        reporter.has_mark("nothing", test_has_mark_callback(false));

        reporter.mark("local_mark");
        reporter.has_mark("local_mark", test_has_mark_callback(true));

        fixture
            .page_metrics
            .expect_get_mark("remote_mark", Some(fixture.now().since_origin()));
        reporter.has_mark("remote_mark", test_has_mark_callback(true));
    }

    // HasLocalMark() should check only local marks.
    #[test]
    fn has_local_mark() {
        let fixture = Fixture::new();
        let reporter = &fixture.reporter;
        assert!(!reporter.has_local_mark("local_mark"));
        reporter.mark("local_mark");
        assert!(reporter.has_local_mark("local_mark"));

        // The page has "remote_mark", but it is not asked.
        assert!(!reporter.has_local_mark("remote_mark"));
    }

    // ClearMark() should clear both local and remote marks.
    #[test]
    fn clear_mark() {
        let fixture = Fixture::new();
        let reporter = &fixture.reporter;
        fixture.page_metrics.expect_clear_mark("remote_mark");
        fixture.page_metrics.expect_clear_mark("local_mark");

        reporter.mark("local_mark");
        reporter.clear_mark("local_mark");
        reporter.clear_mark("remote_mark");
    }

    // Calling both Mark() and Measure() locally should not involve IPC.
    #[test]
    fn mark_and_measure_locally() {
        let fixture = Fixture::new();
        let reporter = &fixture.reporter;

        reporter.mark("start_mark");
        fixture.queue.fast_forward_by(TimeDelta::from_secs(1));
        reporter.measure("start_mark", test_measure_callback());
    }

    // Measure() should accept an optional end mark.
    #[test]
    fn measure_with_end_mark() {
        let fixture = Fixture::new();
        let reporter = &fixture.reporter;

        reporter.mark("start_mark");
        fixture.queue.fast_forward_by(TimeDelta::from_secs(1));
        reporter.mark("end_mark");
        reporter.measure_between_marks("start_mark", "end_mark", test_measure_callback());
    }

    // Measure() should be able to retrieve marks from remote.
    #[test]
    fn measure_retrieve_remote() {
        let fixture = Fixture::new();
        let reporter = &fixture.reporter;
        let remote_mark = fixture.now();
        fixture
            .page_metrics
            .expect_get_mark("remote_mark", Some(remote_mark.since_origin()));
        fixture.queue.fast_forward_by(TimeDelta::from_secs(1));

        reporter.measure("remote_mark", test_measure_callback());
    }

    // Measure() should drop the callback if the start mark is missing locally and
    // remotely. This fulfills the intention of verifying that missing marks do not
    // record metrics.
    #[test]
    fn measure_drops_callback_when_start_mark_missing() {
        let fixture = Fixture::new();
        let reporter = &fixture.reporter;
        fixture
            .page_metrics
            .expect_get_mark("missing_start_mark", None);

        let run_loop = RunLoop::default();
        let guard = QuitOnDrop(Box::new(run_loop.quit_closure()));
        let fail_callback: MeasureCallback = Box::new(move |_delta: TimeDelta| {
            let _guard = &guard;
            panic!("Callback should not be called for missing start mark.");
        });

        reporter.measure("missing_start_mark", fail_callback);

        assert!(run_loop.run(&fixture.queue));
    }

    // Measure() with an explicit end time should drop the callback if the start
    // mark is missing locally and remotely.
    #[test]
    fn measure_with_end_time_drops_callback_when_start_mark_missing() {
        let fixture = Fixture::new();
        let reporter = &fixture.reporter;
        fixture
            .page_metrics
            .expect_get_mark("missing_start_mark", None);

        let run_loop = RunLoop::default();
        let guard = QuitOnDrop(Box::new(run_loop.quit_closure()));
        let fail_callback: MeasureCallback = Box::new(move |_delta: TimeDelta| {
            let _guard = &guard;
            panic!("Callback should not be called for missing start mark.");
        });

        reporter.measure_until("missing_start_mark", fixture.now(), fail_callback);

        assert!(run_loop.run(&fixture.queue));
    }

    // OnUmaReportLongTimeSpan() should record the time between `start` and `end`,
    // including times past the 10 second range of OnUmaReportTime().
    #[test]
    fn uma_report_long_time_span() {
        let fixture = Fixture::new();
        let end = fixture.now();

        fixture.reporter.on_uma_report_long_time_span(
            K_HISTOGRAM,
            end - TimeDelta::from_secs(25),
            end,
        );

        let samples = fixture.uma.histograms().samples(K_HISTOGRAM);
        assert_eq!(samples.len(), 1);
        // The bucket minimum of the C++ test is checked against the sample, which
        // is recorded exactly here.
        assert_eq!(fixture.uma.histograms().count(K_HISTOGRAM, samples[0]), 1);
        assert!(samples[0] > TimeDelta::from_secs(10).in_millis());
        assert!(samples[0] <= TimeDelta::from_secs(25).in_millis());
        // From 1 ms to 1 hour, in 100 buckets.
        assert_eq!(
            fixture.uma.construction_arguments(K_HISTOGRAM),
            Some((1, 3_600_000, 100))
        );
    }

    // OnUmaReportLongTimeSpan() should drop spans that can't be real.
    #[test]
    fn uma_report_long_time_span_drops_invalid_spans() {
        let fixture = Fixture::new();
        let now = fixture.now();

        // Ends before it starts.
        fixture.reporter.on_uma_report_long_time_span(
            K_HISTOGRAM,
            now,
            now - TimeDelta::from_secs(1),
        );
        // Has no start.
        fixture
            .reporter
            .on_uma_report_long_time_span(K_HISTOGRAM, TimeTicks::default(), now);

        assert_eq!(fixture.uma.histograms().total(K_HISTOGRAM), 0);
    }

    // OnUmaReportLongTimeSpan() should record spans that end a little in the
    // future, since some platforms report the next vsync as a frame's presentation
    // time.
    #[test]
    fn uma_report_long_time_span_records_future_end() {
        let fixture = Fixture::new();
        let now = fixture.now();

        fixture.reporter.on_uma_report_long_time_span(
            K_HISTOGRAM,
            now - TimeDelta::from_millis(500),
            now + TimeDelta::from_millis(16),
        );

        assert_eq!(
            fixture.uma.histograms().samples(K_HISTOGRAM),
            vec![TimeDelta::from_millis(516).in_millis()]
        );
    }

    #[test]
    fn has_mark_before_remote_created() {
        let queue = TaskQueue::default();
        let uma = RecordingUma::default();
        let reporter = MetricsReporter::new(Rc::new(queue.clone()), Rc::new(uma));

        let run_loop = RunLoop::default();
        let has_mark_called = Rc::new(Cell::new(false));
        let quit = run_loop.quit_closure();
        let called = Rc::clone(&has_mark_called);
        reporter.has_mark(
            "test_mark",
            Box::new(move |has_mark: bool| {
                called.set(true);
                assert!(has_mark);
                quit();
            }),
        );

        assert!(!has_mark_called.get());

        let page_metrics = Rc::new(MockPageMetrics::default());
        page_metrics.expect_get_mark("test_mark", Some(TimeDelta::from_secs(1)));

        reporter.on_page_remote_created(page_metrics.clone());
        assert!(run_loop.run(&queue));

        assert!(has_mark_called.get());

        // Should not crash before remote created. The page is gone, so the call
        // is dropped, as a message to a page that is gone is.
        drop(page_metrics);
        reporter.clear_mark("test_mark");
    }

    #[test]
    fn measure_before_remote_created() {
        let queue = TaskQueue::default();
        let uma = RecordingUma::default();
        let reporter = MetricsReporter::new(Rc::new(queue.clone()), Rc::new(uma));

        let run_loop = RunLoop::default();
        let measure_called = Rc::new(Cell::new(false));
        let quit = run_loop.quit_closure();
        let called = Rc::clone(&measure_called);
        reporter.measure_until(
            "test_mark",
            TimeTicks::from_origin(TimeDelta::from_secs(2)),
            Box::new(move |delta: TimeDelta| {
                called.set(true);
                assert_eq!(delta, TimeDelta::from_secs(1));
                quit();
            }),
        );

        assert!(!measure_called.get());

        let page_metrics = Rc::new(MockPageMetrics::default());
        page_metrics.expect_get_mark("test_mark", Some(TimeDelta::from_secs(1)));

        reporter.on_page_remote_created(page_metrics.clone());
        assert!(run_loop.run(&queue));

        assert!(measure_called.get());
    }
}
