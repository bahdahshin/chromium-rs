// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/child_histogram_fetcher_impl.{h,cc}`.
//!
//! The C++ uses `base::GlobalHistogramAllocator`, `base::HistogramDeltaSerialization`
//! and the UMA macros. None of these is in this tree. They are replaced by the
//! traits [`TrackingAllocator`], [`AllocatorSetup`] and [`HistogramDeltaSerializer`],
//! which the caller supplies. The UMA macros go to [`Histograms`].
//!
//! The Mojo interfaces are bound with `chromium_mojom`. `Create()` of the
//! factory and the `CreateFetcher()` message are served by
//! [`ChildHistogramFetcherFactoryImpl::create`] and the
//! `ChildHistogramFetcherFactory` implementation. The fetcher needs a
//! serializer for each process, which the caller gives through
//! [`ChildHistogramFetcherFactoryImpl::with_serializer_factory`]. Without one,
//! the `CreateFetcher()` message is refused: its receiver is dropped, so the
//! browser sees the pipe close.

use crate::self_owned::make_self_owned;
use chromium_base::metrics::Histograms;
use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::components::metrics::public::mojom::histogram_fetcher::{
    ChildHistogramFetcher as ChildHistogramFetcherMojom,
    ChildHistogramFetcherFactory as ChildHistogramFetcherFactoryMojom, UmaChildPingStatus,
    UmaPingCallSource,
};
use chromium_mojom::mojo::public::mojom::base::shared_memory::UnsafeSharedMemoryRegion;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

/// `base::PersistentHistogramAllocator` with the calls that the fetcher makes.
pub trait TrackingAllocator {
    /// `UpdateTrackingHistograms()`.
    fn update_tracking_histograms(&self);
    /// `CreateTrackingHistograms(name)`.
    fn create_tracking_histograms(&self, name: &str);
    /// `Name()`.
    fn name(&self) -> String;
}

/// `base::GlobalHistogramAllocator`: whether one is set, and the setup of one
/// with a shared memory region.
pub trait AllocatorSetup {
    /// `GlobalHistogramAllocator::Get()`. `None` if no allocator is set.
    fn global(&self) -> Option<&dyn TrackingAllocator>;
    /// `GlobalHistogramAllocator::CreateWithSharedMemoryRegion(region)`.
    fn create_with_shared_memory_region(&self, region: &UnsafeSharedMemoryRegion);
}

/// `base::HistogramDeltaSerialization`.
pub trait HistogramDeltaSerializer {
    /// `PrepareAndSerializeDeltas(&deltas, include_persistent)`.
    fn prepare_and_serialize_deltas(&mut self, include_persistent: bool) -> Vec<Vec<u8>>;
}

/// Makes the delta serializer of a fetcher. The C++ fetcher creates its own
/// `base::HistogramDeltaSerialization` on the first request.
pub type SerializerFactory = Rc<dyn Fn() -> Box<dyn HistogramDeltaSerializer>>;

/// The names of the UMA histograms that the ping and the factory record.
const LOCAL_HISTOGRAM_NAME: &str = "UMA.LocalHistogram";
const SENT_COUNT_HISTOGRAM_NAME: &str = "Histogram.ChildProcessHistogramSentCount";
const PING_PERIODIC_HISTOGRAM_NAME: &str = "UMA.ChildProcess.Ping.Periodic";
const PING_SHARED_MEMORY_SET_UP_HISTOGRAM_NAME: &str = "UMA.ChildProcess.Ping.SharedMemorySetUp";

/// `ChildHistogramFetcherFactoryImpl`: creates the fetcher once per process.
pub struct ChildHistogramFetcherFactoryImpl {
    /// The C++ `static bool already_called`. Here it is a field, so that a
    /// test can use a new factory.
    already_called: AtomicBool,
    allocator: Rc<dyn AllocatorSetup>,
    histograms: Histograms,
    serializer_factory: Option<SerializerFactory>,
}

impl ChildHistogramFetcherFactoryImpl {
    /// `ChildHistogramFetcherFactoryImpl::ChildHistogramFetcherFactoryImpl()`.
    pub fn new(allocator: Box<dyn AllocatorSetup>, histograms: Histograms) -> Self {
        Self {
            already_called: AtomicBool::new(false),
            allocator: Rc::from(allocator),
            histograms,
            serializer_factory: None,
        }
    }

    /// Sets the factory of the delta serializers. See the module documentation.
    pub fn with_serializer_factory(
        mut self,
        make: impl Fn() -> Box<dyn HistogramDeltaSerializer> + 'static,
    ) -> Self {
        self.serializer_factory = Some(Rc::new(make));
        self
    }

    /// `ChildHistogramFetcherFactoryImpl::Create`: serves this factory on
    /// `receiver` until the browser end is dropped.
    pub fn create(receiver: PendingReceiver<dyn ChildHistogramFetcherFactoryMojom>, factory: Self) {
        let target: Rc<dyn ChildHistogramFetcherFactoryMojom> = Rc::new(factory);
        make_self_owned(receiver, target);
    }

    /// `ChildHistogramFetcherFactoryImpl::CreateFetcher`. The message comes from
    /// the browser process, so a second call is a bug there and panics, as the
    /// C++ `CHECK` does. `serializer` is the delta serializer for the fetcher.
    pub fn create_fetcher_impl(
        &self,
        shared_memory: Option<&UnsafeSharedMemoryRegion>,
        serializer: Box<dyn HistogramDeltaSerializer>,
    ) -> ChildHistogramFetcherImpl {
        let was_called = self.already_called.swap(true, Ordering::SeqCst);
        assert!(!was_called, "CreateFetcher must be received only once");

        // If the shared memory region came on the command line, the global
        // allocator is already set up. Otherwise the region is set up here.
        if let Some(region) = shared_memory {
            assert!(
                self.allocator.global().is_none(),
                "the global histogram allocator is already set"
            );
            self.allocator.create_with_shared_memory_region(region);
            // A local histogram, which is not reported to servers. The server
            // side monitors it.
            self.histograms.record(LOCAL_HISTOGRAM_NAME, 1);
            if let Some(global) = self.allocator.global() {
                global.create_tracking_histograms(&global.name());
            }
        }

        ChildHistogramFetcherImpl::new(serializer, self.histograms.clone())
            .with_allocator(self.allocator.clone())
    }
}

impl ChildHistogramFetcherFactoryMojom for ChildHistogramFetcherFactoryImpl {
    /// `ChildHistogramFetcherFactoryImpl::CreateFetcher` with the Mojo arguments.
    /// Serves a new fetcher on `child_histogram_fetcher`.
    fn create_fetcher(
        &self,
        shared_memory: Option<UnsafeSharedMemoryRegion>,
        child_histogram_fetcher: PendingReceiver<dyn ChildHistogramFetcherMojom>,
    ) {
        // Without a serializer factory the request is refused. The receiver is
        // dropped at the end of this function, which closes the pipe.
        let Some(make_serializer) = self.serializer_factory.clone() else {
            return;
        };
        let fetcher = self.create_fetcher_impl(shared_memory.as_ref(), make_serializer());
        let target: Rc<dyn ChildHistogramFetcherMojom> = Rc::new(fetcher);
        make_self_owned(child_histogram_fetcher, target);
    }
}

/// `ChildHistogramFetcherImpl`: sends the non-persistent histogram deltas to the
/// browser, and answers its pings.
pub struct ChildHistogramFetcherImpl {
    /// `histogram_delta_serialization_`.
    serializer: RefCell<Box<dyn HistogramDeltaSerializer>>,
    /// The C++ `static int count`, which only counts in debug builds. It is a
    /// field here, so that the count is per fetcher.
    sent_count: Cell<i64>,
    histograms: Histograms,
    /// `GlobalHistogramAllocator::Get()`, looked up on each request. `None` if
    /// the fetcher was made without an allocator.
    allocator: Option<Rc<dyn AllocatorSetup>>,
}

impl ChildHistogramFetcherImpl {
    /// `ChildHistogramFetcherImpl::ChildHistogramFetcherImpl()`.
    pub fn new(serializer: Box<dyn HistogramDeltaSerializer>, histograms: Histograms) -> Self {
        Self {
            serializer: RefCell::new(serializer),
            sent_count: Cell::new(0),
            histograms,
            allocator: None,
        }
    }

    /// Sets the allocator whose tracking histograms this fetcher updates on
    /// each request.
    pub fn with_allocator(mut self, allocator: Rc<dyn AllocatorSetup>) -> Self {
        self.allocator = Some(allocator);
        self
    }

    /// Updates the tracking histograms, then prepares the histogram deltas for
    /// transmission. Histograms in persistent storage are left out, on the
    /// assumption that the recipient sees them some other way.
    pub fn deltas(&self) -> Vec<Vec<u8>> {
        if let Some(global) = self.allocator.as_ref().and_then(|a| a.global()) {
            global.update_tracking_histograms();
        }
        self.serializer
            .borrow_mut()
            .prepare_and_serialize_deltas(false)
    }

    /// `ChildHistogramFetcherImpl::GetChildNonPersistentHistogramData`, for
    /// callers that do not use the Mojo callback.
    pub fn get_child_non_persistent_histogram_data(&self) -> Vec<Vec<u8>> {
        let deltas = self.deltas();
        self.record_sent();
        deltas
    }

    /// Counts a reply in the debug-only histogram, as the C++ does when
    /// `NDEBUG` is not defined.
    fn record_sent(&self) {
        if cfg!(debug_assertions) {
            let count = self.sent_count.get().saturating_add(1);
            self.sent_count.set(count);
            self.histograms.record(SENT_COUNT_HISTOGRAM_NAME, count);
        }
    }

    /// `ChildHistogramFetcherImpl::Ping`: records that the child received the
    /// ping, under the histogram for the call source.
    pub fn ping_status(&self, call_source: UmaPingCallSource) {
        let name = match call_source {
            UmaPingCallSource::PERIODIC => PING_PERIODIC_HISTOGRAM_NAME,
            UmaPingCallSource::SHARED_MEMORY_SET_UP => PING_SHARED_MEMORY_SET_UP_HISTOGRAM_NAME,
        };
        self.histograms
            .record(name, UmaChildPingStatus::CHILD_RECEIVED_IPC as i64);
    }
}

impl ChildHistogramFetcherMojom for ChildHistogramFetcherImpl {
    /// Replies with the deltas. The reply is sent before the debug count is
    /// recorded, as in the C++.
    fn get_child_non_persistent_histogram_data(&self, callback: Box<dyn FnOnce(Vec<Vec<u8>>)>) {
        let deltas = self.deltas();
        callback(deltas);
        self.record_sent();
    }

    fn ping(&self, call_source: UmaPingCallSource, callback: Box<dyn FnOnce()>) {
        self.ping_status(call_source);
        callback();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::self_owned::live_count;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings;
    use std::cell::RefCell;

    /// An allocator that is never set up.
    struct NoAllocator;

    impl AllocatorSetup for NoAllocator {
        fn global(&self) -> Option<&dyn TrackingAllocator> {
            None
        }

        fn create_with_shared_memory_region(&self, _region: &UnsafeSharedMemoryRegion) {}
    }

    /// A serializer that always reports one delta.
    struct OneDelta;

    impl HistogramDeltaSerializer for OneDelta {
        fn prepare_and_serialize_deltas(&mut self, include_persistent: bool) -> Vec<Vec<u8>> {
            assert!(!include_persistent, "persistent histograms are left out");
            vec![b"delta".to_vec()]
        }
    }

    fn factory(histograms: &Histograms) -> ChildHistogramFetcherFactoryImpl {
        ChildHistogramFetcherFactoryImpl::new(Box::new(NoAllocator), histograms.clone())
            .with_serializer_factory(|| Box::new(OneDelta))
    }

    #[test]
    fn create_fetcher_serves_deltas_and_pings_until_the_remote_is_dropped() {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let (factory_remote, factory_receiver) =
            bindings::pipe::<dyn ChildHistogramFetcherFactoryMojom>(&queue);
        ChildHistogramFetcherFactoryImpl::create(factory_receiver, factory(&histograms));
        let factory_remote = factory_remote.bind();
        assert_eq!(1, live_count());

        let (fetcher_remote, fetcher_receiver) =
            bindings::pipe::<dyn ChildHistogramFetcherMojom>(&queue);
        factory_remote.call(move |factory| factory.create_fetcher(None, fetcher_receiver));
        let fetcher_remote = fetcher_remote.bind();
        queue.run_until_idle();
        assert_eq!(2, live_count());
        assert!(fetcher_remote.is_connected());

        let replies: Rc<RefCell<Vec<Vec<Vec<u8>>>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = replies.clone();
        fetcher_remote.call(move |fetcher| {
            fetcher.get_child_non_persistent_histogram_data(Box::new(move |deltas| {
                sink.borrow_mut().push(deltas);
            }))
        });
        fetcher_remote.call(|fetcher| fetcher.ping(UmaPingCallSource::PERIODIC, Box::new(|| {})));
        queue.run_until_idle();
        assert_eq!(vec![vec![b"delta".to_vec()]], replies.borrow().clone());
        assert_eq!(
            vec![UmaChildPingStatus::CHILD_RECEIVED_IPC as i64],
            histograms.samples("UMA.ChildProcess.Ping.Periodic")
        );
        let expected_sent: Vec<i64> = if cfg!(debug_assertions) {
            vec![1]
        } else {
            vec![]
        };
        assert_eq!(
            expected_sent,
            histograms.samples("Histogram.ChildProcessHistogramSentCount")
        );

        // Dropping the browser end ends the fetcher, and the factory's binding
        // is still served.
        drop(fetcher_remote);
        queue.run_until_idle();
        assert_eq!(1, live_count());
        drop(factory_remote);
        queue.run_until_idle();
        assert_eq!(0, live_count());
    }

    #[test]
    fn create_fetcher_without_a_serializer_factory_refuses_the_request() {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let (factory_remote, factory_receiver) =
            bindings::pipe::<dyn ChildHistogramFetcherFactoryMojom>(&queue);
        let unconfigured = ChildHistogramFetcherFactoryImpl::new(Box::new(NoAllocator), histograms);
        ChildHistogramFetcherFactoryImpl::create(factory_receiver, unconfigured);
        let factory_remote = factory_remote.bind();

        let (fetcher_remote, fetcher_receiver) =
            bindings::pipe::<dyn ChildHistogramFetcherMojom>(&queue);
        factory_remote.call(move |factory| factory.create_fetcher(None, fetcher_receiver));
        let fetcher_remote = fetcher_remote.bind();
        queue.run_until_idle();
        assert!(!fetcher_remote.is_connected());
        assert_eq!(1, live_count());
    }
}
