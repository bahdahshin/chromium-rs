// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/tracing/public/cpp/perfetto/histogram_samples_data_source.h` and
//! `.cc`.
//!
//! The C++ writes each sample as a Perfetto track event packet, with interned
//! names and the track descriptors. The packets are not encoded here. The trace
//! session is the trait [`HistogramTraceSink`], which receives one
//! [`HistogramSample`] per sample, and does the packet writing. The C++
//! `StatisticsRecorder` observers are the trait [`HistogramObserverRegistry`].
//! The C++ `Register()` is done by the caller, since Perfetto is not in the
//! tree.
//!
//! The process-wide count of global observers is per thread here, and so are
//! the data source instance numbers.

use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

use services_tracing_s1::perfetto_data_source_names::HISTOGRAM_SAMPLE_SOURCE_NAME;
use services_tracing_s2::perfetto_model::{
    ChromiumHistogramSamplesConfig, HistogramSample as ConfigHistogramSample,
};

/// `base::HistogramBase::Sample32`.
pub type Sample32 = i32;

/// The state of the trace session that a data source writes to. The C++ keeps
/// it in the custom TLS state of the trace context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionState {
    /// The data source that the session was started with, if it records only
    /// some histograms. `None` means it records all of them.
    pub instance: Option<u64>,
    /// `filter_histogram_names`.
    pub filter_histogram_names: bool,
}

/// The track that a sample is written on: `perfetto::ProcessTrack::Current()`
/// and `perfetto::ThreadTrack::Current()` of the thread that records it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackIds {
    /// `ProcessTrack::pid`, as the trace stores it.
    pub pid: i32,
    /// `ThreadTrack::tid`, as the trace stores it.
    pub tid: i32,
}

/// One sample, as it is written to the trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistogramSample<'a> {
    pub event_id: Option<u64>,
    /// The name. It is not written when `filter_histogram_names` is set.
    pub histogram_name: &'a str,
    pub name_hash: u64,
    pub sample: Sample32,
    pub filter_histogram_names: bool,
    /// The process and thread track of the recording thread.
    pub track: TrackIds,
    /// Whether the data source records all histograms. The incremental state is
    /// reset with this value at the first sample.
    pub records_all_histograms: bool,
}

/// The trace session on this thread. `Trace()` of the C++ does nothing when
/// no session is active, and this trait says so.
pub trait HistogramTraceSink {
    /// The session of the data source, or `None` when no session is active.
    fn active_session(&self) -> Option<SessionState>;

    /// The process and thread track of the calling thread, as the trace sink
    /// names them.
    fn current_track(&self) -> TrackIds;

    /// Writes one sample. The C++ writes the packet and resets the incremental
    /// state on the first sample of a session.
    fn write_sample(&self, sample: &HistogramSample<'_>);
}

/// A callback for samples, which receives the event id, the name, its hash and
/// the sample.
pub type SampleCallback = Rc<dyn Fn(Option<u64>, &str, u64, Sample32)>;

/// `base::StatisticsRecorder`: the global sample callback and the scoped
/// observers of one histogram.
pub trait HistogramObserverRegistry {
    /// `SetGlobalSampleCallback()`. `None` removes it.
    fn set_global_sample_callback(&self, callback: Option<SampleCallback>);

    /// `ScopedHistogramSampleObserver(histogram_name, callback)`. The observer
    /// stays until the returned value is dropped.
    fn add_histogram_observer(
        &self,
        histogram_name: &str,
        callback: SampleCallback,
    ) -> Box<dyn Any>;
}

thread_local! {
    /// `g_num_global_sample_observers`.
    static NUM_GLOBAL_SAMPLE_OBSERVERS: Cell<usize> = const { Cell::new(0) };
    /// The next data source instance number.
    static NEXT_INSTANCE: Cell<u64> = const { Cell::new(1) };
}

/// `HistogramSamplesDataSource::OnMetricSampleImpl()`.
fn on_metric_sample_impl(
    sink: &dyn HistogramTraceSink,
    event_id: Option<u64>,
    histogram_name: &str,
    name_hash: u64,
    sample: Sample32,
    instance: Option<u64>,
) {
    // The trace lambda runs only when a session is active.
    let Some(session) = sink.active_session() else {
        return;
    };
    if instance != session.instance {
        return;
    }
    sink.write_sample(&HistogramSample {
        event_id,
        histogram_name,
        name_hash,
        sample,
        filter_histogram_names: session.filter_histogram_names,
        track: sink.current_track(),
        records_all_histograms: instance.is_none(),
    });
}

/// `HistogramSamplesDataSource::OnAnyMetricSample()`: a sample of any
/// histogram, from the global callback.
fn on_any_metric_sample(
    sink: &dyn HistogramTraceSink,
    histogram_name: &str,
    name_hash: u64,
    sample: Sample32,
    event_id: Option<u64>,
) {
    on_metric_sample_impl(sink, event_id, histogram_name, name_hash, sample, None);
}

/// `MaybeReferenceValue()`.
///
/// # Panics
///
/// Panics if the value does not fit in a sample, as the C++ `checked_cast` does.
fn maybe_reference_value(value: Option<u64>) -> Option<Sample32> {
    value.map(|value| Sample32::try_from(value).expect("the reference value fits in a sample"))
}

/// The reference range of one observer: the min and max values of the config.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ReferenceRange {
    lower: Option<Sample32>,
    upper: Option<Sample32>,
}

/// `HistogramSamplesDataSource::OnMetricSample()`: a sample of one histogram,
/// kept only when it is in the reference range.
fn on_metric_sample(
    sink: &dyn HistogramTraceSink,
    instance: u64,
    range: ReferenceRange,
    event_id: Option<u64>,
    histogram_name: &str,
    name_hash: u64,
    sample: Sample32,
) {
    if range.lower.is_some_and(|lower| sample < lower)
        || range.upper.is_some_and(|upper| sample > upper)
    {
        return;
    }
    on_metric_sample_impl(
        sink,
        event_id,
        histogram_name,
        name_hash,
        sample,
        Some(instance),
    );
}

/// `HistogramSamplesDataSource`.
pub struct HistogramSamplesDataSource {
    instance: u64,
    sink: Rc<dyn HistogramTraceSink>,
    registry: Rc<dyn HistogramObserverRegistry>,
    monitored_histograms: Vec<ConfigHistogramSample>,
    /// `histogram_observers_`: removed when they are dropped, in `OnStop`.
    histogram_observers: Vec<Box<dyn Any>>,
    filter_histogram_names: bool,
}

impl HistogramSamplesDataSource {
    /// The constructor.
    pub fn new(
        sink: Rc<dyn HistogramTraceSink>,
        registry: Rc<dyn HistogramObserverRegistry>,
    ) -> Self {
        let instance = NEXT_INSTANCE.with(|next| {
            let instance = next.get();
            next.set(instance + 1);
            instance
        });
        Self {
            instance,
            sink,
            registry,
            monitored_histograms: Vec::new(),
            histogram_observers: Vec::new(),
            filter_histogram_names: false,
        }
    }

    /// `filter_histogram_names()`.
    pub fn filter_histogram_names(&self) -> bool {
        self.filter_histogram_names
    }

    /// `records_all_histograms()`: no histogram is named in the config.
    pub fn records_all_histograms(&self) -> bool {
        self.monitored_histograms.is_empty()
    }

    /// `OnSetup(args)`. `chromium_histogram_samples_raw` is the serialized
    /// config, and `parse` is `ChromiumHistogramSamplesConfig::ParseFromString`.
    /// An empty one is ignored, and so is one that does not parse, as in C++
    /// (the C++ logs the second).
    pub fn on_setup(
        &mut self,
        chromium_histogram_samples_raw: &[u8],
        parse: &dyn Fn(&[u8]) -> Option<ChromiumHistogramSamplesConfig>,
    ) {
        if chromium_histogram_samples_raw.is_empty() {
            return;
        }
        let Some(config) = parse(chromium_histogram_samples_raw) else {
            return;
        };
        self.filter_histogram_names = config.filter_histogram_names;
        self.monitored_histograms.extend(config.histograms);
    }

    /// `OnStart(args)`. Observers are added for the monitored histograms. The
    /// global callback is set when the first data source without a list starts.
    pub fn on_start(&mut self) {
        if self.monitored_histograms.is_empty() {
            let previous = NUM_GLOBAL_SAMPLE_OBSERVERS.with(|count| {
                let previous = count.get();
                count.set(previous + 1);
                previous
            });
            if previous == 0 {
                let sink = Rc::clone(&self.sink);
                self.registry.set_global_sample_callback(Some(Rc::new(
                    move |event_id: Option<u64>,
                          histogram_name: &str,
                          name_hash: u64,
                          sample: Sample32| {
                        on_any_metric_sample(
                            sink.as_ref(),
                            histogram_name,
                            name_hash,
                            sample,
                            event_id,
                        )
                    },
                )));
            }
        }
        for histogram in &self.monitored_histograms {
            let range = ReferenceRange {
                lower: maybe_reference_value(histogram.min_value),
                upper: maybe_reference_value(histogram.max_value),
            };
            let sink = Rc::clone(&self.sink);
            let instance = self.instance;
            let observer = self.registry.add_histogram_observer(
                &histogram.histogram_name,
                Rc::new(
                    move |event_id: Option<u64>,
                          histogram_name: &str,
                          name_hash: u64,
                          sample: Sample32| {
                        on_metric_sample(
                            sink.as_ref(),
                            instance,
                            range,
                            event_id,
                            histogram_name,
                            name_hash,
                            sample,
                        )
                    },
                ),
            );
            self.histogram_observers.push(observer);
        }
    }

    /// `OnFlush(args)`: nothing to do.
    pub fn on_flush(&mut self) {}

    /// `OnStop(args)`.
    pub fn on_stop(&mut self) {
        if self.monitored_histograms.is_empty() {
            let previous = NUM_GLOBAL_SAMPLE_OBSERVERS.with(|count| {
                let previous = count.get();
                count.set(previous.saturating_sub(1));
                previous
            });
            if previous == 1 {
                self.registry.set_global_sample_callback(None);
            }
        }
        self.histogram_observers.clear();
    }
}

/// The name of the data source, which the caller registers with Perfetto.
pub const DATA_SOURCE_NAME: &str = HISTOGRAM_SAMPLE_SOURCE_NAME;

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::metrics_hashes::hash_metric_name;
    use std::cell::RefCell;

    /// Serializes a config for the test. The C++ test serializes a protobuf,
    /// which is not in the tree: here the filter flag is the first byte, and
    /// each histogram name follows a newline.
    fn serialize(config: &ChromiumHistogramSamplesConfig) -> Vec<u8> {
        let mut bytes = vec![u8::from(config.filter_histogram_names)];
        for histogram in &config.histograms {
            bytes.push(b'\n');
            bytes.extend_from_slice(histogram.histogram_name.as_bytes());
        }
        bytes
    }

    /// `ChromiumHistogramSamplesConfig::ParseFromString()` for [`serialize`].
    fn parse(bytes: &[u8]) -> Option<ChromiumHistogramSamplesConfig> {
        let (&flag, rest) = bytes.split_first()?;
        let histograms = rest
            .split(|&byte| byte == b'\n')
            .skip(1)
            .map(|name| {
                Some(ConfigHistogramSample {
                    histogram_name: String::from_utf8(name.to_vec()).ok()?,
                    ..ConfigHistogramSample::default()
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(ChromiumHistogramSamplesConfig {
            filter_histogram_names: flag != 0,
            histograms,
        })
    }

    /// What the trace shows for one sample. The name is absent when the names
    /// are filtered.
    #[derive(Debug, PartialEq, Eq)]
    struct Row {
        name: Option<String>,
        name_hash: u64,
        sample: Sample32,
        track: TrackIds,
    }

    thread_local! {
        /// The thread id of the test threads. The OS thread id is not reachable
        /// with std alone, so each test thread takes the next number.
        static TEST_TID: Cell<i32> = const { Cell::new(0) };
    }

    /// The track of the calling test thread: the process id, and the thread
    /// number, which is set once per thread.
    fn current_fake_track() -> TrackIds {
        let tid = TEST_TID.with(|tid| {
            if tid.get() == 0 {
                static NEXT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(1);
                tid.set(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
            }
            tid.get()
        });
        TrackIds {
            pid: i32::try_from(std::process::id()).expect("a process id fits in i32"),
            tid,
        }
    }

    #[derive(Default)]
    struct FakeSink {
        session: Cell<Option<SessionState>>,
        rows: RefCell<Vec<Row>>,
    }

    impl HistogramTraceSink for FakeSink {
        fn active_session(&self) -> Option<SessionState> {
            self.session.get()
        }

        fn current_track(&self) -> TrackIds {
            current_fake_track()
        }

        fn write_sample(&self, sample: &HistogramSample<'_>) {
            let name = (!sample.filter_histogram_names).then(|| sample.histogram_name.to_owned());
            self.rows.borrow_mut().push(Row {
                name,
                name_hash: sample.name_hash,
                sample: sample.sample,
                track: sample.track,
            });
        }
    }

    #[derive(Default)]
    struct Observers {
        next_id: usize,
        list: Vec<(usize, String, SampleCallback)>,
    }

    #[derive(Default)]
    struct FakeRegistryState {
        global: RefCell<Option<SampleCallback>>,
        observers: RefCell<Observers>,
    }

    /// The `StatisticsRecorder` of the test. Histograms are recorded through
    /// [`FakeRegistry::record`].
    #[derive(Clone, Default)]
    struct FakeRegistry(Rc<FakeRegistryState>);

    /// Removes its observer when dropped, as the scoped observer does.
    struct FakeObserver {
        state: Rc<FakeRegistryState>,
        id: usize,
    }

    impl Drop for FakeObserver {
        fn drop(&mut self) {
            self.state
                .observers
                .borrow_mut()
                .list
                .retain(|(id, _, _)| *id != self.id);
        }
    }

    impl HistogramObserverRegistry for FakeRegistry {
        fn set_global_sample_callback(&self, callback: Option<SampleCallback>) {
            *self.0.global.borrow_mut() = callback;
        }

        fn add_histogram_observer(
            &self,
            histogram_name: &str,
            callback: SampleCallback,
        ) -> Box<dyn Any> {
            let mut observers = self.0.observers.borrow_mut();
            let id = observers.next_id;
            observers.next_id += 1;
            observers
                .list
                .push((id, histogram_name.to_owned(), callback));
            Box::new(FakeObserver {
                state: Rc::clone(&self.0),
                id,
            })
        }
    }

    impl FakeRegistry {
        /// Records one sample. The global callback runs first, then the
        /// observers of the histogram. The callbacks run without a borrow of
        /// the registry, since they can add and drop observers.
        fn record(&self, histogram_name: &str, sample: Sample32) {
            let name_hash = hash_metric_name(histogram_name);
            let global = self.0.global.borrow().clone();
            let observers: Vec<SampleCallback> = self
                .0
                .observers
                .borrow()
                .list
                .iter()
                .filter(|(_, name, _)| name == histogram_name)
                .map(|(_, _, callback)| Rc::clone(callback))
                .collect();
            if let Some(global) = global {
                global(None, histogram_name, name_hash, sample);
            }
            for observer in observers {
                observer(None, histogram_name, name_hash, sample);
            }
        }
    }

    /// A trace session. The data source is set up with the config, and then
    /// started. Its samples go to the sink until it stops.
    struct Trace {
        data_source: HistogramSamplesDataSource,
        sink: Rc<FakeSink>,
        registry: FakeRegistry,
    }

    impl Trace {
        fn start(config: Option<&ChromiumHistogramSamplesConfig>) -> Self {
            let sink = Rc::new(FakeSink::default());
            let registry = FakeRegistry::default();
            let mut data_source =
                HistogramSamplesDataSource::new(sink.clone(), Rc::new(registry.clone()));
            let raw = config.map(serialize).unwrap_or_default();
            data_source.on_setup(&raw, &parse);
            // `TlsState`: the instance is set only when some histograms are named.
            let instance = (!data_source.records_all_histograms()).then_some(data_source.instance);
            sink.session.set(Some(SessionState {
                instance,
                filter_histogram_names: data_source.filter_histogram_names(),
            }));
            data_source.on_start();
            Self {
                data_source,
                sink,
                registry,
            }
        }

        /// Stops the session, and returns the rows that it wrote.
        fn stop(&mut self) -> Vec<Row> {
            self.data_source.on_stop();
            self.sink.session.set(None);
            std::mem::take(&mut *self.sink.rows.borrow_mut())
        }
    }

    #[test]
    fn record_all_histograms_without_track_event() {
        let mut trace = Trace::start(None);
        assert!(trace.data_source.records_all_histograms());
        trace.registry.record("Test.Histogram.All", 42);
        assert_eq!(
            trace.stop(),
            vec![Row {
                name: Some("Test.Histogram.All".to_owned()),
                name_hash: hash_metric_name("Test.Histogram.All"),
                sample: 42,
                track: current_fake_track(),
            }]
        );
    }

    #[test]
    fn multiple_histogram_samples() {
        let mut trace = Trace::start(None);
        trace.registry.record("Test.Histogram.A", 10);
        trace.registry.record("Test.Histogram.B", 20);
        trace.registry.record("Test.Histogram.A", 30);
        let samples: Vec<(Option<String>, Sample32)> = trace
            .stop()
            .into_iter()
            .map(|row| (row.name, row.sample))
            .collect();
        assert_eq!(
            samples,
            vec![
                (Some("Test.Histogram.A".to_owned()), 10),
                (Some("Test.Histogram.B".to_owned()), 20),
                (Some("Test.Histogram.A".to_owned()), 30),
            ]
        );
    }

    #[test]
    fn filter_histogram_names_for_privacy() {
        let config = ChromiumHistogramSamplesConfig {
            filter_histogram_names: true,
            histograms: Vec::new(),
        };
        let mut trace = Trace::start(Some(&config));
        assert!(trace.data_source.filter_histogram_names());
        trace.registry.record("Test.Histogram.Private", 42);
        assert_eq!(
            trace.stop(),
            vec![Row {
                name: None,
                name_hash: hash_metric_name("Test.Histogram.Private"),
                sample: 42,
                track: current_fake_track(),
            }]
        );
    }

    #[test]
    fn named_histograms_are_observed_only() {
        // Derived from `OnStart()` and `OnMetricSample()`: an observer is
        // added for each named histogram, and no global callback is set.
        let config = ChromiumHistogramSamplesConfig {
            filter_histogram_names: false,
            histograms: vec![ConfigHistogramSample {
                histogram_name: "Test.Histogram.A".to_owned(),
                ..ConfigHistogramSample::default()
            }],
        };
        let mut trace = Trace::start(Some(&config));
        assert!(!trace.data_source.records_all_histograms());
        trace.registry.record("Test.Histogram.A", 10);
        trace.registry.record("Test.Histogram.B", 20);
        assert_eq!(
            trace.stop(),
            vec![Row {
                name: Some("Test.Histogram.A".to_owned()),
                name_hash: hash_metric_name("Test.Histogram.A"),
                sample: 10,
                track: current_fake_track(),
            }]
        );
    }

    #[test]
    fn emits_process_and_thread_track_descriptors() {
        // The C++ test reads the pid and tid of the track from the trace of a
        // sample recorded on this thread: they are the process and thread track.
        let mut trace = Trace::start(None);
        trace.registry.record("Test.Histogram.TrackInfo", 77);
        let rows = trace.stop();
        let expected_pid = i32::try_from(std::process::id()).expect("a process id fits in i32");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name.as_deref(), Some("Test.Histogram.TrackInfo"));
        assert_eq!(rows[0].sample, 77);
        assert_eq!(rows[0].track.pid, expected_pid);
        assert_eq!(rows[0].track.tid, current_fake_track().tid);
        // Another thread gets another track, with the same process.
        let other = std::thread::spawn(|| (current_fake_track(), current_fake_track()))
            .join()
            .expect("the thread finished");
        assert_eq!(other.0, other.1);
        assert_eq!(other.0.pid, expected_pid);
        assert_ne!(other.0.tid, rows[0].track.tid);
    }

    /// Records samples around the range `min_value` to `max_value`, and
    /// returns those that are written.
    fn samples_in_range(min_value: Option<u64>, max_value: Option<u64>) -> Vec<Sample32> {
        let registry = FakeRegistry::default();
        let sink = Rc::new(FakeSink::default());
        let mut source = HistogramSamplesDataSource::new(sink.clone(), Rc::new(registry.clone()));
        source.on_setup(b"config", &|_| {
            Some(ChromiumHistogramSamplesConfig {
                filter_histogram_names: false,
                histograms: vec![ConfigHistogramSample {
                    histogram_name: "Test.Range".to_owned(),
                    min_value,
                    max_value,
                }],
            })
        });
        sink.session.set(Some(SessionState {
            instance: Some(source.instance),
            filter_histogram_names: false,
        }));
        source.on_start();
        for sample in [-1, 9, 10, 15, 20, 21] {
            registry.record("Test.Range", sample);
        }
        source.on_stop();
        let samples = sink.rows.borrow().iter().map(|row| row.sample).collect();
        samples
    }

    #[test]
    fn samples_outside_the_reference_range_are_left_out() {
        assert_eq!(samples_in_range(Some(10), Some(20)), vec![10, 15, 20]);
        assert_eq!(samples_in_range(Some(10), None), vec![10, 15, 20, 21]);
        assert_eq!(samples_in_range(None, Some(10)), vec![-1, 9, 10]);
        assert_eq!(samples_in_range(None, None), vec![-1, 9, 10, 15, 20, 21]);
    }

    #[test]
    #[should_panic(expected = "fits in a sample")]
    fn a_reference_value_beyond_the_sample_type_panics() {
        maybe_reference_value(Some(1 << 31));
    }
}
