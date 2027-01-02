// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/net_log/net_log_proxy_source.{h,cc}`.
//!
//! The mojo pipes are not owned here. The caller passes the sink, which is
//! called on the thread of the task queue, and forwards the capture mode calls
//! of the `NetLogProxySource` mojo interface to `update_capture_modes`.

use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};

use chromium_base::task::{RemotePoster, TaskQueue};
use chromium_base::time::TimeTicks;
use chromium_base::value::Dict;
use chromium_mojom::services::network::public::mojom::net_log::{
    NetLogEventPhase as MojomNetLogEventPhase, NetLogProxySink,
    NetLogProxySource as NetLogProxySourceMojom,
};
use chromium_mojom::services::network::public::mojom::network_param::NetLogSource as MojomNetLogSource;
use net_log_s1::net_log::{NetLog, SharedObserver, ThreadSafeObserver};
use net_log_s1::net_log_capture_mode::{
    net_log_capture_mode_set_contains, NetLogCaptureMode, NetLogCaptureModeSet,
};
use net_log_s1::net_log_entry::NetLogEntry;
use net_log_s1::net_log_event_type::{NetLogEventPhase, NetLogEventType};
use net_log_s1::net_log_source::NetLogSource;

/// The sink of the entries. It is shared with the posted tasks, and cleared
/// when the source shuts down, so that the tasks that are still queued do
/// nothing. This plays the role of the `WeakPtr` of the C++ code.
type SharedSink = Arc<Mutex<Option<Box<dyn NetLogProxySink + Send>>>>;

/// `NetLogProxySource`: when capture is on, registers a NetLog observer and
/// sends every NetLog event to the sink.
pub struct NetLogProxySource {
    sink: SharedSink,
    observer: SharedObserver,
}

/// The NetLog observer of the source. The NetLog may call it on any thread.
struct ProxyObserver {
    task_thread: ThreadId,
    poster: RemotePoster,
    sink: SharedSink,
}

impl NetLogProxySource {
    /// `NetLogProxySource`. The queue is the task queue of the sequence that
    /// owns the source.
    pub fn new(sink: Box<dyn NetLogProxySink + Send>, queue: &TaskQueue) -> Self {
        let task_thread = thread::current().id();
        let poster = queue.remote_poster();
        let sink: SharedSink = Arc::new(Mutex::new(Some(sink)));
        let observer: SharedObserver = Arc::new(Mutex::new(ProxyObserver {
            task_thread,
            poster: poster.clone(),
            sink: sink.clone(),
        }));
        Self { sink, observer }
    }

    /// `ShutDown`: removes the observer and drops the sink.
    pub fn shut_down(&self) {
        self.update_capture_modes_inner(0);
        // Invalidates the tasks that are still queued, as `InvalidateWeakPtrs`
        // does in C++.
        self.sink_take();
    }

    fn sink_take(&self) {
        // The sink is dropped after the lock is released.
        let taken = self.sink.lock().ok().and_then(|mut sink| sink.take());
        drop(taken);
    }

    /// `UpdateCaptureModes`. The C++ code checks that it runs on the task
    /// queue; this port does not.
    fn update_capture_modes_inner(&self, new_modes: NetLogCaptureModeSet) {
        let net_log = NetLog::get();
        // Not capturing, remove the observer if it is attached.
        if new_modes == 0 {
            if net_log.has_observer(&self.observer) {
                net_log.remove_observer(&self.observer);
            }
            return;
        }
        // Register the observer at the lowest capture mode set in `new_modes`:
        // the common case has one observer, and with several capture modes
        // this is the safe fallback. The C++ code has NOTREACHED() after the
        // loop, which this port does not reach, since `new_modes` is not 0 here
        // and has a bit set for one of the four modes.
        for mode in [
            NetLogCaptureMode::HeavilyRedacted,
            NetLogCaptureMode::Default,
            NetLogCaptureMode::IncludeSensitive,
            NetLogCaptureMode::Everything,
        ] {
            if net_log_capture_mode_set_contains(mode, new_modes) {
                if net_log.has_observer(&self.observer) {
                    if net_log.observer_capture_mode(&self.observer) == Some(mode) {
                        // Already listening at the desired level.
                        return;
                    }
                    // Listening at the wrong level, remove the observer.
                    net_log.remove_observer(&self.observer);
                }
                net_log.add_observer(self.observer.clone(), mode);
                return;
            }
        }
    }
}

impl Drop for NetLogProxySource {
    fn drop(&mut self) {
        self.update_capture_modes_inner(0);
        self.sink_take();
    }
}

impl NetLogProxySourceMojom for NetLogProxySource {
    fn update_capture_modes(&self, modes: u8) {
        self.update_capture_modes_inner(modes);
    }
}

impl ThreadSafeObserver for ProxyObserver {
    fn on_add_entry(&mut self, entry: &NetLogEntry) {
        if thread::current().id() == self.task_thread {
            send_net_log_entry(
                &self.sink,
                entry.r#type,
                entry.source,
                entry.phase,
                entry.time,
                entry.params.clone(),
            );
            return;
        }
        let sink = self.sink.clone();
        let (event_type, source, phase, time) =
            (entry.r#type, entry.source, entry.phase, entry.time);
        let params = entry.params.clone();
        self.poster.post(move || {
            send_net_log_entry(&sink, event_type, source, phase, time, params);
        });
    }
}

/// `SendNetLogEntry`: sends one entry. It does nothing once the sink is gone.
fn send_net_log_entry(
    sink: &SharedSink,
    event_type: NetLogEventType,
    source: NetLogSource,
    phase: NetLogEventPhase,
    time: TimeTicks,
    params: Dict,
) {
    let Ok(sink) = sink.lock() else {
        return;
    };
    if let Some(sink) = sink.as_ref() {
        sink.add_entry(
            event_type as u32,
            to_mojom_source(source),
            to_mojom_phase(phase),
            time,
            params,
        );
    }
}

/// The mojo form of an event phase.
fn to_mojom_phase(phase: NetLogEventPhase) -> MojomNetLogEventPhase {
    match phase {
        NetLogEventPhase::Begin => MojomNetLogEventPhase::BEGIN,
        NetLogEventPhase::End => MojomNetLogEventPhase::END,
        NetLogEventPhase::None => MojomNetLogEventPhase::NONE,
    }
}

/// The mojo form of a NetLog source, as the StructTraits of the C++ code
/// convert it.
fn to_mojom_source(source: NetLogSource) -> MojomNetLogSource {
    MojomNetLogSource {
        source_type: source.r#type as u32,
        source_id: source.id,
        start_time: source.start_time,
    }
}
