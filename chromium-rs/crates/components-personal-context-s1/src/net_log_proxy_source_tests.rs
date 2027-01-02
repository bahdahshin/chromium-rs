// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `net_log_proxy_source`, ported from
//! `net_log_proxy_source_unittest.cc`. The NetLog is one per process, so the
//! tests take a lock and run one at a time.

use std::sync::{Arc, Mutex, MutexGuard};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeTicks;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::network::public::mojom::net_log::{
    NetLogEventPhase as MojomNetLogEventPhase, NetLogProxySink, NetLogProxySource as _,
};
use chromium_mojom::services::network::public::mojom::network_param::NetLogSource as MojomNetLogSource;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log::{NetLog, SharedCaptureModeObserver, ThreadSafeCaptureModeObserver};
use net_log_s1::net_log_capture_mode::{
    net_log_capture_mode_to_bit, NetLogCaptureMode, NetLogCaptureModeSet,
};
use net_log_s1::net_log_event_type::{NetLogEventPhase, NetLogEventType};
use net_log_s1::net_log_source_type::NetLogSourceType;

use crate::net_log_proxy_source::NetLogProxySource;

/// Serializes the tests, since they share the one NetLog of the process.
static NET_LOG_LOCK: Mutex<()> = Mutex::new(());

fn lock_net_log() -> MutexGuard<'static, ()> {
    NET_LOG_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

/// One entry that the fake sink received.
#[derive(Clone, Debug)]
struct ProxiedEntry {
    event_type: u32,
    source: MojomNetLogSource,
    phase: NetLogEventPhase,
    params: Dict,
}

/// The sink of the tests. It records every entry.
#[derive(Clone, Default)]
struct FakeNetLogProxySink {
    entries: Arc<Mutex<Vec<ProxiedEntry>>>,
}

impl FakeNetLogProxySink {
    fn entries(&self) -> Vec<ProxiedEntry> {
        self.entries
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }
}

impl NetLogProxySink for FakeNetLogProxySink {
    fn add_entry(
        &self,
        event_type: u32,
        source: MojomNetLogSource,
        phase: MojomNetLogEventPhase,
        _time: TimeTicks,
        params: Dict,
    ) {
        let phase = match phase {
            MojomNetLogEventPhase::BEGIN => NetLogEventPhase::Begin,
            MojomNetLogEventPhase::END => NetLogEventPhase::End,
            MojomNetLogEventPhase::NONE => NetLogEventPhase::None,
        };
        self.entries
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(ProxiedEntry {
                event_type,
                source,
                phase,
                params,
            });
    }
}

/// Records the capture modes that the NetLog reports. Each call must match the
/// next expected value.
struct NetLogCaptureModeWaiter {
    expected_modes: Mutex<Vec<NetLogCaptureModeSet>>,
}

impl ThreadSafeCaptureModeObserver for NetLogCaptureModeWaiter {
    fn on_capture_mode_updated(&mut self, modes: NetLogCaptureModeSet) {
        let mut expected = self
            .expected_modes
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        assert!(
            !expected.is_empty(),
            "NetLogCaptureModeWaiter called too many times, modes = {modes}"
        );
        assert_eq!(expected.remove(0), modes);
    }
}

/// Registers a waiter with the NetLog. The waiter is removed when the guard is
/// dropped, and `done` says whether every expected mode arrived.
struct WaiterGuard {
    waiter: Arc<Mutex<NetLogCaptureModeWaiter>>,
    observer: SharedCaptureModeObserver,
}

impl WaiterGuard {
    fn new(expected_modes: Vec<NetLogCaptureModeSet>) -> Self {
        let waiter = Arc::new(Mutex::new(NetLogCaptureModeWaiter {
            expected_modes: Mutex::new(expected_modes),
        }));
        let observer: SharedCaptureModeObserver = waiter.clone();
        NetLog::get().add_capture_mode_observer(observer.clone());
        Self { waiter, observer }
    }

    /// Whether every expected mode has been reported.
    fn done(&self) -> bool {
        let waiter = self
            .waiter
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let expected = waiter
            .expected_modes
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        expected.is_empty()
    }
}

impl Drop for WaiterGuard {
    fn drop(&mut self) {
        NetLog::get().remove_capture_mode_observer(&self.observer);
    }
}

/// `NetLogCaptureModeToParams`: the params that name the capture mode.
fn net_log_capture_mode_to_params(capture_mode: NetLogCaptureMode) -> Dict {
    let name = match capture_mode {
        NetLogCaptureMode::HeavilyRedacted => "kHeavilyRedacted",
        NetLogCaptureMode::Default => "kDefault",
        NetLogCaptureMode::IncludeSensitive => "kIncludeSensitive",
        NetLogCaptureMode::Everything => "kEverything",
    };
    let mut dict = Dict::new();
    dict.insert("capture_mode".to_owned(), Value::String(name.to_owned()));
    dict
}

fn string_param<'a>(params: &'a Dict, name: &str) -> Option<&'a str> {
    match params.get(name) {
        Some(Value::String(text)) => Some(text.as_str()),
        _ => None,
    }
}

#[test]
fn proxies_params_of_least_sensitive_capture_mode() {
    let _lock = lock_net_log();
    let queue = TaskQueue::default();
    let sink = FakeNetLogProxySink::default();
    let proxy_source = NetLogProxySource::new(Box::new(sink.clone()), &queue);

    let source0 = NetLogWithSource::make(Some(NetLog::get()), NetLogSourceType::UrlRequest);
    let waiter = WaiterGuard::new(vec![net_log_capture_mode_to_bit(
        NetLogCaptureMode::IncludeSensitive,
    )]);
    proxy_source.update_capture_modes(net_log_capture_mode_to_bit(
        NetLogCaptureMode::IncludeSensitive,
    ));
    // The NetLog reports the change at once, since the test is on one thread.
    assert!(waiter.done());
    drop(waiter);

    source0.add_entry_with_capture_mode(
        NetLogEventType::RequestAlive,
        NetLogEventPhase::Begin,
        net_log_capture_mode_to_params,
    );
    let waiter = WaiterGuard::new(vec![
        0,
        net_log_capture_mode_to_bit(NetLogCaptureMode::Default),
    ]);
    proxy_source.update_capture_modes(
        net_log_capture_mode_to_bit(NetLogCaptureMode::Default)
            | net_log_capture_mode_to_bit(NetLogCaptureMode::IncludeSensitive),
    );
    // Listening at the default level only, as that is the lowest level in the
    // capture mode set.
    assert!(waiter.done());
    drop(waiter);

    source0.add_entry_with_capture_mode(
        NetLogEventType::Failed,
        NetLogEventPhase::None,
        net_log_capture_mode_to_params,
    );
    proxy_source.update_capture_modes(net_log_capture_mode_to_bit(NetLogCaptureMode::Default));
    // The observer capture mode does not change, so no waiter is needed.
    source0.add_entry_with_capture_mode(
        NetLogEventType::RequestAlive,
        NetLogEventPhase::End,
        net_log_capture_mode_to_params,
    );

    let entries = sink.entries();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].event_type, NetLogEventType::RequestAlive as u32);
    assert_eq!(
        entries[0].source.source_type,
        NetLogSourceType::UrlRequest as u32
    );
    assert_eq!(entries[0].source.source_id, source0.source().id);
    assert_eq!(entries[0].phase, NetLogEventPhase::Begin);
    assert_eq!(entries[0].params.len(), 1);
    assert_eq!(
        string_param(&entries[0].params, "capture_mode"),
        Some("kIncludeSensitive")
    );

    assert_eq!(entries[1].event_type, NetLogEventType::Failed as u32);
    assert_eq!(
        entries[1].source.source_type,
        NetLogSourceType::UrlRequest as u32
    );
    assert_eq!(entries[1].source.source_id, source0.source().id);
    assert_eq!(entries[1].phase, NetLogEventPhase::None);
    assert_eq!(entries[1].params.len(), 1);
    assert_eq!(
        string_param(&entries[1].params, "capture_mode"),
        Some("kDefault")
    );

    assert_eq!(entries[2].event_type, NetLogEventType::RequestAlive as u32);
    assert_eq!(
        entries[2].source.source_type,
        NetLogSourceType::UrlRequest as u32
    );
    assert_eq!(entries[2].source.source_id, source0.source().id);
    assert_eq!(entries[2].phase, NetLogEventPhase::End);
    assert_eq!(entries[2].params.len(), 1);
    assert_eq!(
        string_param(&entries[2].params, "capture_mode"),
        Some("kDefault")
    );

    proxy_source.shut_down();
}
