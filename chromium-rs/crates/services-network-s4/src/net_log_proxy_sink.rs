// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/net_log_proxy_sink.h` and
//! `services/network/net_log_proxy_sink.cc`.
//!
//! The sink is an observer of the NetLog, and the NetLog calls its observers
//! on any thread. The observer must therefore be `Send`, and it cannot hold the
//! sink, which is shared on one thread only. It holds the task runner of the
//! sink instead, and posts the capture mode updates to it, as the C++ does.
//! The posted task finds the sink by its ID in a registry of the thread, which
//! is the `WeakPtr` of the C++ (`weak_this_`).
//!
//! The NetLog is passed to the constructor, since C++ uses `NetLog::Get()`:
//! a test can then use a NetLog of its own.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use chromium_base::time::TimeTicks;
use chromium_base::value::Dict;
use chromium_mojom::bindings::{PendingReceiver, PendingRemote, ReceiverSet, RemoteSet};
use chromium_mojom::services::network::public::mojom::net_log::{
    NetLogEventPhase as MojoNetLogEventPhase, NetLogProxySink as MojoNetLogProxySink,
    NetLogProxySource,
};
use chromium_mojom::services::network::public::mojom::network_param::NetLogSource as MojoNetLogSource;
use net_log_s1::net_log::{NetLog, SharedCaptureModeObserver, ThreadSafeCaptureModeObserver};
use net_log_s1::net_log_capture_mode::NetLogCaptureModeSet;
use net_log_s1::net_log_event_type::{NetLogEventPhase, NetLogEventType};
use net_log_s1::net_log_source::NetLogSource;
use net_log_s1::net_log_source_type::NetLogSourceType;

use crate::network_connection_tracker::SequencedTaskRunner;

thread_local! {
    /// The sinks that were made on this thread, by ID. A task that is posted
    /// from another thread cannot hold the sink, so it finds it here.
    static SINKS: RefCell<HashMap<u64, Weak<Inner>>> = RefCell::new(HashMap::new());
}

/// The source of the IDs of the sinks. An ID is never used twice.
static NEXT_SINK_ID: AtomicU64 = AtomicU64::new(1);

/// `NetLogProxySink::OnCaptureModeUpdated`, once the task runs on the sink's
/// sequence. A sink that has been dropped is ignored.
fn on_capture_mode_updated_on_sequence(sink_id: u64, modes: NetLogCaptureModeSet) {
    let Some(inner) = SINKS.with(|sinks| sinks.borrow().get(&sink_id).and_then(Weak::upgrade))
    else {
        return;
    };
    inner
        .proxy_source_remotes
        .call_all(move |source| source.update_capture_modes(modes));
}

/// The NetLog observer of a sink, which is `Send`. It is told of the capture
/// mode changes on any thread, and posts them to the sink's sequence.
struct CaptureModeForwarder {
    sink_id: u64,
    task_runner: Arc<dyn SequencedTaskRunner>,
}

impl ThreadSafeCaptureModeObserver for CaptureModeForwarder {
    /// `OnCaptureModeUpdated`. Called with the NetLog's lock held, so the
    /// update is only posted here, not sent.
    fn on_capture_mode_updated(&mut self, modes: NetLogCaptureModeSet) {
        let sink_id = self.sink_id;
        if !self.task_runner.runs_tasks_in_current_sequence() {
            self.task_runner.post_task(Box::new(move || {
                on_capture_mode_updated_on_sequence(sink_id, modes);
            }));
            return;
        }
        on_capture_mode_updated_on_sequence(sink_id, modes);
    }
}

/// The state of a sink that the receivers and the observer share.
struct Inner {
    /// The key of the sink in the registry of its thread.
    id: u64,
    /// The NetLog that the sink watches and adds entries to.
    net_log: &'static NetLog,
    /// `task_runner_`: the sequence the sink lives on.
    task_runner: Arc<dyn SequencedTaskRunner>,
    /// `proxy_source_remotes_`.
    proxy_source_remotes: RemoteSet<dyn NetLogProxySource>,
    /// `proxy_sink_receivers_`.
    proxy_sink_receivers: ReceiverSet<dyn MojoNetLogProxySink>,
    /// The observer that is registered with the NetLog.
    capture_mode_observer: SharedCaptureModeObserver,
}

/// The receiver of one `NetLogProxySink` pipe. It is the implementation of
/// the interface that the receiver set holds. It refers to the sink, and knows
/// its own receiver ID, so that a bad message can close its pipe.
struct SinkEndpoint {
    sink: Weak<Inner>,
    receiver_id: Cell<u64>,
}

/// `network::NetLogProxySink`: receives the events of other processes and adds
/// them to the NetLog, and tells the attached sources of the capture modes.
pub struct NetLogProxySink {
    inner: Rc<Inner>,
}

impl NetLogProxySink {
    /// The constructor. The sink lives on the calling sequence, which is
    /// `task_runner`. It observes `net_log` (`NetLog::Get()` in C++).
    pub fn new(net_log: &'static NetLog, task_runner: Arc<dyn SequencedTaskRunner>) -> Self {
        let sink_id = NEXT_SINK_ID.fetch_add(1, Ordering::Relaxed);
        let capture_mode_observer: SharedCaptureModeObserver =
            Arc::new(Mutex::new(CaptureModeForwarder {
                sink_id,
                task_runner: Arc::clone(&task_runner),
            }));
        let inner = Rc::new(Inner {
            id: sink_id,
            net_log,
            task_runner,
            proxy_source_remotes: RemoteSet::default(),
            proxy_sink_receivers: ReceiverSet::default(),
            capture_mode_observer: Arc::clone(&capture_mode_observer),
        });
        SINKS.with(|sinks| {
            sinks.borrow_mut().insert(sink_id, Rc::downgrade(&inner));
        });
        net_log.add_capture_mode_observer(capture_mode_observer);
        Self { inner }
    }

    /// `AttachSource`. Attaches a source of external NetLog events. The source
    /// is removed when its pipes are closed.
    pub fn attach_source(
        &self,
        proxy_source_remote: PendingRemote<dyn NetLogProxySource>,
        proxy_sink_receiver: PendingReceiver<dyn MojoNetLogProxySink>,
    ) {
        debug_assert!(self.inner.task_runner.runs_tasks_in_current_sequence());

        // Initialize the source with the current capture modes, since the
        // NetLog may already be capturing.
        let modes = self.inner.net_log.observer_capture_modes();
        let bound_remote = proxy_source_remote.bind();
        bound_remote.call(move |source| source.update_capture_modes(modes));
        self.inner.proxy_source_remotes.add(bound_remote.unbind());

        let endpoint = Rc::new(SinkEndpoint {
            sink: Rc::downgrade(&self.inner),
            receiver_id: Cell::new(0),
        });
        let target: Rc<dyn MojoNetLogProxySink> = endpoint.clone();
        let receiver_id = self
            .inner
            .proxy_sink_receivers
            .add(target, proxy_sink_receiver);
        endpoint.receiver_id.set(receiver_id);
    }

    /// The number of attached sources. Used by tests.
    #[cfg(test)]
    fn source_count(&self) -> usize {
        self.inner.proxy_source_remotes.len()
    }
}

impl Drop for NetLogProxySink {
    /// `~NetLogProxySink`: stops observing the capture modes.
    fn drop(&mut self) {
        self.inner
            .net_log
            .remove_capture_mode_observer(&self.inner.capture_mode_observer);
        let id = self.inner.id;
        SINKS.with(|sinks| {
            sinks.borrow_mut().remove(&id);
        });
    }
}

impl MojoNetLogProxySink for SinkEndpoint {
    /// `AddEntry`. A bad message closes the pipe that sent it, as
    /// `mojo::ReportBadMessage` does.
    fn add_entry(
        &self,
        r#type: u32,
        net_log_source: MojoNetLogSource,
        phase: MojoNetLogEventPhase,
        time: TimeTicks,
        params: Dict,
    ) {
        let Some(inner) = self.sink.upgrade() else {
            return;
        };
        let report_bad_message = |inner: &Inner| {
            inner.proxy_sink_receivers.remove(self.receiver_id.get());
        };

        // A source that is not bound is never sent: its ID is the invalid one.
        if net_log_source.source_id == NetLogSource::INVALID_ID {
            report_bad_message(&inner);
            return;
        }
        let Some(event_type) = NetLogEventType::ALL
            .iter()
            .copied()
            .find(|event_type| *event_type as u32 == r#type)
        else {
            report_bad_message(&inner);
            return;
        };
        let Some(source_type) = NetLogSourceType::ALL
            .iter()
            .copied()
            .find(|source_type| *source_type as u32 == net_log_source.source_type)
        else {
            report_bad_message(&inner);
            return;
        };
        let phase = match phase {
            MojoNetLogEventPhase::BEGIN => NetLogEventPhase::Begin,
            MojoNetLogEventPhase::END => NetLogEventPhase::End,
            MojoNetLogEventPhase::NONE => NetLogEventPhase::None,
        };
        let source = NetLogSource::with_start_time(
            source_type,
            net_log_source.source_id,
            net_log_source.start_time,
        );
        inner
            .net_log
            .add_entry_at_time_with_materialized_params(event_type, &source, phase, time, params);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;
    use chromium_base::value::Value;
    use chromium_mojom::bindings::{pipe, Receiver};
    use net_log_s1::net_log::{SharedObserver, ThreadSafeObserver};
    use net_log_s1::net_log_capture_mode::{net_log_capture_mode_to_bit, NetLogCaptureMode};
    use net_log_s1::net_log_entry::NetLogEntry;
    use net_log_s1::net_log_event_type::NetLogEventType;
    use std::collections::VecDeque;
    use std::sync::atomic::AtomicBool;
    use std::thread::{self, ThreadId};

    /// A task runner for the thread of the test. Posted tasks run when the test
    /// runs them, on the thread that runs them.
    struct FakeRunner {
        thread: ThreadId,
        tasks: Mutex<Vec<Box<dyn FnOnce() + Send>>>,
    }

    impl FakeRunner {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                thread: thread::current().id(),
                tasks: Mutex::new(Vec::new()),
            })
        }

        /// Runs the posted tasks. Returns how many there were.
        fn run_posted(&self) -> usize {
            let tasks = std::mem::take(&mut *self.tasks.lock().unwrap());
            let count = tasks.len();
            for task in tasks {
                task();
            }
            count
        }
    }

    impl SequencedTaskRunner for FakeRunner {
        fn runs_tasks_in_current_sequence(&self) -> bool {
            thread::current().id() == self.thread
        }

        fn post_task(&self, task: Box<dyn FnOnce() + Send>) {
            self.tasks.lock().unwrap().push(task);
        }
    }

    /// Runs the mojo calls and the posted tasks until neither is left.
    fn pump(queue: &TaskQueue, runner: &FakeRunner) {
        loop {
            queue.run_until_idle();
            if runner.run_posted() == 0 && queue.pending_count() == 0 {
                return;
            }
        }
    }

    /// `FakeNetLogProxySource`: records the capture modes it is told.
    #[derive(Default)]
    struct FakeSource {
        updates: RefCell<VecDeque<u8>>,
    }

    impl NetLogProxySource for FakeSource {
        fn update_capture_modes(&self, modes: u8) {
            self.updates.borrow_mut().push_back(modes);
        }
    }

    /// `WaitForUpdateCaptureModes`: exactly one update must have come.
    fn wait_for_update(queue: &TaskQueue, runner: &FakeRunner, source: &FakeSource) -> u8 {
        pump(queue, runner);
        let mut updates = source.updates.borrow_mut();
        assert_eq!(updates.len(), 1, "exactly one update");
        updates.pop_front().unwrap_or_default()
    }

    /// The NetLog observer of the test. It records the entries it gets, and
    /// removes itself from the NetLog when it is dropped, as the
    /// `RecordingNetLogObserver` does.
    struct Recorder {
        entries: Arc<Mutex<Vec<NetLogEntry>>>,
        added: Arc<AtomicBool>,
    }

    impl ThreadSafeObserver for Recorder {
        fn on_add_entry(&mut self, entry: &NetLogEntry) {
            self.entries.lock().unwrap().push(entry.clone());
            self.added.store(true, Ordering::SeqCst);
        }
    }

    struct RecordingObserver {
        net_log: &'static NetLog,
        observer: SharedObserver,
        entries: Arc<Mutex<Vec<NetLogEntry>>>,
        added: Arc<AtomicBool>,
    }

    impl RecordingObserver {
        fn new(net_log: &'static NetLog, capture_mode: NetLogCaptureMode) -> Self {
            let entries = Arc::new(Mutex::new(Vec::new()));
            let added = Arc::new(AtomicBool::new(false));
            let observer: SharedObserver = Arc::new(Mutex::new(Recorder {
                entries: Arc::clone(&entries),
                added: Arc::clone(&added),
            }));
            net_log.add_observer(Arc::clone(&observer), capture_mode);
            Self {
                net_log,
                observer,
                entries,
                added,
            }
        }

        fn entries(&self) -> Vec<NetLogEntry> {
            self.entries.lock().unwrap().clone()
        }
    }

    impl Drop for RecordingObserver {
        fn drop(&mut self) {
            self.net_log.remove_observer(&self.observer);
        }
    }

    fn mojo_source(start_time: TimeTicks, source_id: u32) -> MojoNetLogSource {
        MojoNetLogSource {
            source_type: NetLogSourceType::UrlRequest as u32,
            source_id,
            start_time,
        }
    }

    #[test]
    fn test_multiple_observers() {
        let queue = TaskQueue::default();
        let runner = FakeRunner::new();
        let net_log: &'static NetLog = Box::leak(Box::new(NetLog::new()));
        let sink = NetLogProxySink::new(net_log, runner.clone());

        let (source_remote, source_receiver) = pipe::<dyn NetLogProxySource>(&queue);
        let source = Rc::new(FakeSource::default());
        let source_target: Rc<dyn NetLogProxySource> = source.clone();
        let _source_bound: Receiver<dyn NetLogProxySource> = source_receiver.bind(source_target);
        let (sink_pending_remote, sink_receiver) = pipe::<dyn MojoNetLogProxySink>(&queue);
        let sink_remote = sink_pending_remote.bind();
        sink.attach_source(source_remote, sink_receiver);

        // Attaching should notify with the current capture modeset.
        assert_eq!(0, wait_for_update(&queue, &runner, &source));

        let observer1 = RecordingObserver::new(net_log, NetLogCaptureMode::IncludeSensitive);
        assert_eq!(
            net_log_capture_mode_to_bit(NetLogCaptureMode::IncludeSensitive),
            wait_for_update(&queue, &runner, &source)
        );

        // Create observer2 on a different thread.
        let observer2 =
            thread::spawn(move || RecordingObserver::new(net_log, NetLogCaptureMode::Default))
                .join()
                .expect("the thread that makes the observer does not panic");
        assert_eq!(
            net_log_capture_mode_to_bit(NetLogCaptureMode::IncludeSensitive)
                | net_log_capture_mode_to_bit(NetLogCaptureMode::Default),
            wait_for_update(&queue, &runner, &source)
        );

        let source1_start_time = TimeTicks::default() + TimeDelta::from_millis(10);
        let source1_event0_time = source1_start_time + TimeDelta::from_millis(1);
        let mut source1_event0_params = Dict::new();
        source1_event0_params.insert("hello".to_string(), Value::String("world".to_string()));
        let params_for_call = source1_event0_params.clone();
        sink_remote.call(move |sink| {
            sink.add_entry(
                NetLogEventType::RequestAlive as u32,
                mojo_source(source1_start_time, 1),
                MojoNetLogEventPhase::BEGIN,
                source1_event0_time,
                params_for_call,
            );
        });
        pump(&queue, &runner);
        assert!(observer1.added.load(Ordering::SeqCst));

        let entries = observer1.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].r#type, NetLogEventType::RequestAlive);
        assert_eq!(entries[0].source.r#type, NetLogSourceType::UrlRequest);
        assert_eq!(entries[0].source.id, 1);
        assert_eq!(entries[0].source.start_time, source1_start_time);
        assert_eq!(entries[0].phase, NetLogEventPhase::Begin);
        assert_eq!(entries[0].time, source1_event0_time);
        assert!(entries[0].has_params());
        assert_eq!(entries[0].params, source1_event0_params);

        let entries2 = observer2.entries();
        assert_eq!(entries2.len(), 1);
        assert_eq!(entries[0].r#type, entries2[0].r#type);
        assert_eq!(entries[0].source, entries2[0].source);
        assert_eq!(entries[0].phase, entries2[0].phase);
        assert_eq!(entries[0].time, entries2[0].time);
        assert_eq!(entries[0].params, entries2[0].params);

        drop(observer1);
        assert_eq!(
            net_log_capture_mode_to_bit(NetLogCaptureMode::Default),
            wait_for_update(&queue, &runner, &source)
        );

        // Destroy observer2 on a different thread.
        thread::spawn(move || drop(observer2))
            .join()
            .expect("the thread that drops the observer does not panic");
        assert_eq!(0, wait_for_update(&queue, &runner, &source));
        assert_eq!(sink.source_count(), 1);
    }

    #[test]
    fn test_attach_after_observer_added() {
        let queue = TaskQueue::default();
        let runner = FakeRunner::new();
        let net_log: &'static NetLog = Box::leak(Box::new(NetLog::new()));

        // Start observing before creating and attaching the sink.
        let observer1 = RecordingObserver::new(net_log, NetLogCaptureMode::IncludeSensitive);

        let sink = NetLogProxySink::new(net_log, runner.clone());
        let (source_remote, source_receiver) = pipe::<dyn NetLogProxySource>(&queue);
        let source = Rc::new(FakeSource::default());
        let source_target: Rc<dyn NetLogProxySource> = source.clone();
        let _source_bound: Receiver<dyn NetLogProxySource> = source_receiver.bind(source_target);
        let (_sink_pending_remote, sink_receiver) = pipe::<dyn MojoNetLogProxySink>(&queue);
        sink.attach_source(source_remote, sink_receiver);

        // Attaching should notify with the current capture modeset.
        assert_eq!(
            net_log_capture_mode_to_bit(NetLogCaptureMode::IncludeSensitive),
            wait_for_update(&queue, &runner, &source)
        );

        drop(observer1);
        assert_eq!(0, wait_for_update(&queue, &runner, &source));
    }

    #[test]
    fn invalid_source_closes_the_pipe() {
        let queue = TaskQueue::default();
        let runner = FakeRunner::new();
        let net_log: &'static NetLog = Box::leak(Box::new(NetLog::new()));
        let sink = NetLogProxySink::new(net_log, runner.clone());
        let (_source_remote, _source_receiver) = pipe::<dyn NetLogProxySource>(&queue);
        let (sink_pending_remote, sink_receiver) = pipe::<dyn MojoNetLogProxySink>(&queue);
        let sink_remote = sink_pending_remote.bind();
        let (source_remote, _unused) = pipe::<dyn NetLogProxySource>(&queue);
        sink.attach_source(source_remote, sink_receiver);
        assert_eq!(sink.inner.proxy_sink_receivers.len(), 1);

        // Source ID 0 is the invalid one: the message is bad, and the pipe is closed.
        sink_remote.call(move |sink| {
            sink.add_entry(
                NetLogEventType::RequestAlive as u32,
                mojo_source(TimeTicks::default(), NetLogSource::INVALID_ID),
                MojoNetLogEventPhase::BEGIN,
                TimeTicks::default(),
                Dict::new(),
            );
        });
        pump(&queue, &runner);
        assert_eq!(sink.inner.proxy_sink_receivers.len(), 0);
        assert!(!sink_remote.is_connected());
    }
}
