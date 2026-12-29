// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::NetLog` from `net/log/net_log.h` and `net/log/net_log.cc`.
//!
//! Observers are shared, because the NetLog calls them on the thread that adds
//! an entry. The C++ keeps raw pointers to them and the NetLog does not own
//! them. Here the registry holds an `Arc` to each one, and the caller keeps
//! another, so an observer cannot be freed while it is registered.

use crate::clock::{ticks_now, time_now};
use crate::heavily_redacted_allowlist::is_heavily_redacted_param_allowed;
use crate::net_log_capture_mode::{
    net_log_capture_mode_set_contains, net_log_capture_mode_to_bit, NetLogCaptureMode,
    NetLogCaptureModeSet,
};
use crate::net_log_entry::NetLogEntry;
use crate::net_log_event_type::{NetLogEventPhase, NetLogEventType};
use crate::net_log_source::NetLogSource;
use crate::net_log_source_type::NetLogSourceType;
use crate::net_log_values::net_log_params_with_string;
use chromium_base::time::{Time, TimeTicks};
use chromium_base::value::{Dict, Value};
use std::sync::atomic::{AtomicI32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

/// An observer of the NetLog. `on_add_entry` is called with the NetLog's lock
/// held, so it is never called concurrently. An observer must not call back
/// into the NetLog.
pub trait ThreadSafeObserver: Send {
    /// `OnAddEntry`.
    fn on_add_entry(&mut self, entry: &NetLogEntry);
}

/// An observer that is told when the set of capture modes changes.
pub trait ThreadSafeCaptureModeObserver: Send {
    /// `OnCaptureModeUpdated`. Called with the NetLog's lock held.
    fn on_capture_mode_updated(&mut self, modes: NetLogCaptureModeSet);
}

/// An observer, as the NetLog holds it.
pub type SharedObserver = Arc<Mutex<dyn ThreadSafeObserver>>;

/// A capture mode observer, as the NetLog holds it.
pub type SharedCaptureModeObserver = Arc<Mutex<dyn ThreadSafeCaptureModeObserver>>;

/// `NetLog`'s performance sanity check on the number of observers.
const MAX_OBSERVERS: usize = 20;

#[derive(Default)]
struct Registry {
    /// In the order they were added, with the capture mode of each.
    observers: Vec<(SharedObserver, NetLogCaptureMode)>,
    capture_mode_observers: Vec<SharedCaptureModeObserver>,
}

/// `net::NetLog`: the log that observers watch.
pub struct NetLog {
    /// `lock_`. Guards the registry.
    lock: Mutex<Registry>,
    /// The last source id given out. The next one is one more.
    last_id: AtomicI32,
    /// The capture modes of all observers. Zero when there are none.
    observer_capture_modes: AtomicU8,
}

static NET_LOG: OnceLock<NetLog> = OnceLock::new();

impl NetLog {
    /// `NetLog::Get()`: the singleton, which lives for the whole program.
    pub fn get() -> &'static NetLog {
        NET_LOG.get_or_init(NetLog::new)
    }

    /// A new NetLog. The C++ constructor takes a pass key, so that only the
    /// singleton and `NetLogWithSource` make one. Here any caller can make one,
    /// for its own use or for tests.
    pub fn new() -> Self {
        Self {
            lock: Mutex::new(Registry::default()),
            last_id: AtomicI32::new(0),
            observer_capture_modes: AtomicU8::new(0),
        }
    }

    fn registry(&self) -> MutexGuard<'_, Registry> {
        self.lock.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `InitializeSourceIdPartition`: makes the ids start in the other half of
    /// the range, so that events of another process do not clash. It must be
    /// called before any id is given out.
    pub fn initialize_source_id_partition(&self) {
        let old_value = self.last_id.swap(i32::MIN, Ordering::Relaxed);
        debug_assert_eq!(
            old_value, 0,
            "initialize_source_id_partition called after next_id, or twice"
        );
    }

    /// `AddEntry` with no parameters.
    pub fn add_entry(
        &self,
        event_type: NetLogEventType,
        source: &NetLogSource,
        phase: NetLogEventPhase,
    ) {
        self.add_entry_with_params(event_type, source, phase, Dict::new);
    }

    /// `AddEntry` with parameters that do not depend on the capture mode. They
    /// are only computed when the NetLog is capturing.
    pub fn add_entry_with_params<F: FnOnce() -> Dict>(
        &self,
        event_type: NetLogEventType,
        source: &NetLogSource,
        phase: NetLogEventPhase,
        get_params: F,
    ) {
        if !self.is_capturing() {
            return;
        }
        self.add_entry_with_materialized_params(event_type, source, phase, get_params());
    }

    /// `AddEntry` with parameters that depend on the capture mode. They are
    /// computed once for each capture mode that has an observer.
    pub fn add_entry_with_capture_mode<F: Fn(NetLogCaptureMode) -> Dict>(
        &self,
        event_type: NetLogEventType,
        source: &NetLogSource,
        phase: NetLogEventPhase,
        get_params: F,
    ) {
        if !self.is_capturing() {
            return;
        }
        self.add_entry_internal(event_type, source, phase, &get_params);
    }

    /// `AddGlobalEntry`: an event with its own new source and no parameters.
    pub fn add_global_entry(&self, event_type: NetLogEventType) {
        self.add_entry(
            event_type,
            &NetLogSource::new(NetLogSourceType::None, self.next_id()),
            NetLogEventPhase::None,
        );
    }

    /// `AddGlobalEntry` with parameters that do not depend on the capture mode.
    pub fn add_global_entry_with_params<F: FnOnce() -> Dict>(
        &self,
        event_type: NetLogEventType,
        get_params: F,
    ) {
        self.add_entry_with_params(
            event_type,
            &NetLogSource::new(NetLogSourceType::None, self.next_id()),
            NetLogEventPhase::None,
            get_params,
        );
    }

    /// `AddGlobalEntry` with parameters that depend on the capture mode.
    pub fn add_global_entry_with_capture_mode<F: Fn(NetLogCaptureMode) -> Dict>(
        &self,
        event_type: NetLogEventType,
        get_params: F,
    ) {
        self.add_entry_with_capture_mode(
            event_type,
            &NetLogSource::new(NetLogSourceType::None, self.next_id()),
            NetLogEventPhase::None,
            get_params,
        );
    }

    /// `AddGlobalEntryWithStringParams`: an event with one string parameter.
    pub fn add_global_entry_with_string_params(
        &self,
        event_type: NetLogEventType,
        name: &str,
        value: &str,
    ) {
        self.add_global_entry_with_params(event_type, || net_log_params_with_string(name, value));
    }

    /// `NextID`: a source id that no other call returns. It is never zero.
    pub fn next_id(&self) -> u32 {
        self.last_id.fetch_add(1, Ordering::Relaxed).wrapping_add(1) as u32
    }

    /// `IsCapturing`: whether any observer is attached.
    pub fn is_capturing(&self) -> bool {
        self.observer_capture_modes() != 0
    }

    /// `GetObserverCaptureModes`: the capture modes of all observers, as bits.
    pub fn observer_capture_modes(&self) -> NetLogCaptureModeSet {
        self.observer_capture_modes.load(Ordering::Relaxed)
    }

    /// `AddObserver`: attaches `observer` with its capture mode.
    pub fn add_observer(&self, observer: SharedObserver, capture_mode: NetLogCaptureMode) {
        let mut registry = self.registry();
        debug_assert!(!registry
            .observers
            .iter()
            .any(|(attached, _)| Arc::ptr_eq(attached, &observer)));
        debug_assert!(registry.observers.len() < MAX_OBSERVERS);
        registry.observers.push((observer, capture_mode));
        self.update_observer_capture_modes(&registry);
    }

    /// `RemoveObserver`. Returns false if the observer was not attached, where
    /// the C++ crashes.
    pub fn remove_observer(&self, observer: &SharedObserver) -> bool {
        let mut registry = self.registry();
        let Some(index) = registry
            .observers
            .iter()
            .position(|(attached, _)| Arc::ptr_eq(attached, observer))
        else {
            return false;
        };
        registry.observers.remove(index);
        self.update_observer_capture_modes(&registry);
        true
    }

    /// `AddCaptureModeObserver`.
    pub fn add_capture_mode_observer(&self, observer: SharedCaptureModeObserver) {
        let mut registry = self.registry();
        debug_assert!(!registry
            .capture_mode_observers
            .iter()
            .any(|attached| Arc::ptr_eq(attached, &observer)));
        debug_assert!(registry.capture_mode_observers.len() < MAX_OBSERVERS);
        registry.capture_mode_observers.push(observer);
    }

    /// `RemoveCaptureModeObserver`. Returns false if the observer was not
    /// attached, where the C++ crashes.
    pub fn remove_capture_mode_observer(&self, observer: &SharedCaptureModeObserver) -> bool {
        let mut registry = self.registry();
        let Some(index) = registry
            .capture_mode_observers
            .iter()
            .position(|attached| Arc::ptr_eq(attached, observer))
        else {
            return false;
        };
        registry.capture_mode_observers.remove(index);
        true
    }

    /// `ThreadSafeObserver::net_log`: whether `observer` is attached to this
    /// NetLog.
    pub fn has_observer(&self, observer: &SharedObserver) -> bool {
        self.registry()
            .observers
            .iter()
            .any(|(attached, _)| Arc::ptr_eq(attached, observer))
    }

    /// Whether `observer` is attached to this NetLog as a capture mode observer.
    pub fn has_capture_mode_observer(&self, observer: &SharedCaptureModeObserver) -> bool {
        self.registry()
            .capture_mode_observers
            .iter()
            .any(|attached| Arc::ptr_eq(attached, observer))
    }

    /// `ThreadSafeObserver::capture_mode`: the capture mode `observer` is
    /// attached with, or `None` if it is not attached.
    pub fn observer_capture_mode(&self, observer: &SharedObserver) -> Option<NetLogCaptureMode> {
        self.registry()
            .observers
            .iter()
            .find(|(attached, _)| Arc::ptr_eq(attached, observer))
            .map(|(_, capture_mode)| *capture_mode)
    }

    /// `UpdateObserverCaptureModes`: recomputes the modes and tells the capture
    /// mode observers. Called with the registry locked.
    fn update_observer_capture_modes(&self, registry: &Registry) {
        let mut capture_mode_set: NetLogCaptureModeSet = 0;
        for (_, capture_mode) in &registry.observers {
            capture_mode_set |= net_log_capture_mode_to_bit(*capture_mode);
        }

        self.observer_capture_modes
            .store(capture_mode_set, Ordering::Relaxed);

        for observer in &registry.capture_mode_observers {
            observer
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .on_capture_mode_updated(capture_mode_set);
        }
    }

    /// `TickCountToString`: the milliseconds since the origin of the ticks, in
    /// decimal. Strings are used, since integers may overflow.
    pub fn tick_count_to_string(time: TimeTicks) -> String {
        time.since_origin().in_millis().to_string()
    }

    /// `TimeToString`: a wall-clock time as ticks, for values that do not need
    /// to be precise.
    pub fn time_to_string(time: Time) -> String {
        // Both clocks are read now, so the difference is kept.
        let ticks = ticks_now() - (time_now() - time);
        Self::tick_count_to_string(ticks)
    }

    /// `GetEventTypesAsValue`: a dictionary from each event type name to its
    /// value.
    pub fn get_event_types_as_value() -> Value {
        let mut dict = Dict::new();
        for (index, event_type) in NetLogEventType::ALL.iter().enumerate() {
            dict.insert(event_type.label().to_owned(), Value::Int(index as i32));
        }
        Value::Dict(dict)
    }

    /// `SourceTypeToString`.
    pub const fn source_type_to_string(source_type: NetLogSourceType) -> &'static str {
        source_type.label()
    }

    /// `GetSourceTypesAsValue`: a dictionary from each source type name to its
    /// value.
    pub fn get_source_types_as_value() -> Value {
        let mut dict = Dict::new();
        for (index, source_type) in NetLogSourceType::ALL.iter().enumerate() {
            dict.insert(source_type.label().to_owned(), Value::Int(index as i32));
        }
        Value::Dict(dict)
    }

    /// `EventPhaseToString`.
    pub const fn event_phase_to_string(event_phase: NetLogEventPhase) -> &'static str {
        match event_phase {
            NetLogEventPhase::Begin => "PHASE_BEGIN",
            NetLogEventPhase::End => "PHASE_END",
            NetLogEventPhase::None => "PHASE_NONE",
        }
    }

    /// `AddEntryInternal`: makes the parameters for each capture mode that has
    /// an observer, and gives the entry to the observers of that mode.
    fn add_entry_internal(
        &self,
        event_type: NetLogEventType,
        source: &NetLogSource,
        phase: NetLogEventPhase,
        get_params: &dyn Fn(NetLogCaptureMode) -> Dict,
    ) {
        let observer_capture_modes = self.observer_capture_modes();

        for capture_mode in NetLogCaptureMode::ALL {
            if !net_log_capture_mode_set_contains(capture_mode, observer_capture_modes) {
                continue;
            }

            let mut params = get_params(capture_mode);
            if capture_mode == NetLogCaptureMode::HeavilyRedacted {
                heavily_redact_params(&mut params);
            }

            let entry = NetLogEntry::new(event_type, *source, phase, ticks_now(), params);

            let registry = self.registry();
            for (observer, observer_mode) in &registry.observers {
                if *observer_mode == capture_mode {
                    observer
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .on_add_entry(&entry);
                }
            }
        }
    }

    /// `AddEntryWithMaterializedParams`.
    fn add_entry_with_materialized_params(
        &self,
        event_type: NetLogEventType,
        source: &NetLogSource,
        phase: NetLogEventPhase,
        params: Dict,
    ) {
        self.add_entry_at_time_with_materialized_params(
            event_type,
            source,
            phase,
            ticks_now(),
            params,
        );
    }

    /// `AddEntryAtTimeWithMaterializedParams`. The caller must know that the
    /// NetLog is capturing, and that the parameters suit the capture modes.
    /// Observers of the heavily redacted mode get the redacted parameters, and
    /// the others get all of them.
    pub fn add_entry_at_time_with_materialized_params(
        &self,
        event_type: NetLogEventType,
        source: &NetLogSource,
        phase: NetLogEventPhase,
        time: TimeTicks,
        params: Dict,
    ) {
        let capture_modes = self.observer_capture_modes();
        let heavily_redacted_bit = net_log_capture_mode_to_bit(NetLogCaptureMode::HeavilyRedacted);
        let has_heavily_redacted_observers = capture_modes & heavily_redacted_bit != 0;
        let has_non_heavily_redacted_observers = capture_modes & !heavily_redacted_bit != 0;

        let non_heavily_redacted_entry = has_non_heavily_redacted_observers
            .then(|| NetLogEntry::new(event_type, *source, phase, time, params.clone()));

        let heavily_redacted_entry = has_heavily_redacted_observers.then(|| {
            let mut redacted = params;
            heavily_redact_params(&mut redacted);
            NetLogEntry::new(event_type, *source, phase, time, redacted)
        });

        let registry = self.registry();
        for (observer, observer_mode) in &registry.observers {
            let entry = if *observer_mode == NetLogCaptureMode::HeavilyRedacted {
                heavily_redacted_entry.as_ref()
            } else {
                non_heavily_redacted_entry.as_ref()
            };
            if let Some(entry) = entry {
                observer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .on_add_entry(entry);
            }
        }
    }
}

impl Default for NetLog {
    fn default() -> Self {
        Self::new()
    }
}

/// `HeavilyRedactParams`: keeps only the parameters on the allowlist.
fn heavily_redact_params(params: &mut Dict) {
    params.retain(|name, _| is_heavily_redacted_param_allowed(name));
}

#[cfg(test)]
mod tests {
    // The C++ tests use the singleton and mock time. These use a NetLog of
    // their own, since tests run in parallel, and real time, since the NetLog
    // reads the system clock. See the module documentation of the crate.
    use super::*;
    use std::thread;

    const THREADS: usize = 10;
    const EVENTS: usize = 100;

    fn capture_mode_params(capture_mode: NetLogCaptureMode) -> Dict {
        let mut dict = Dict::new();
        dict.insert("capture_mode".to_owned(), Value::Int(capture_mode as i32));
        dict
    }

    fn add_event(net_log: &NetLog) {
        net_log.add_global_entry_with_capture_mode(NetLogEventType::Cancelled, capture_mode_params);
    }

    /// The entries an observer has seen, which tests read.
    #[derive(Default)]
    struct RecordingObserver {
        entries: Vec<NetLogEntry>,
    }

    impl ThreadSafeObserver for RecordingObserver {
        fn on_add_entry(&mut self, entry: &NetLogEntry) {
            self.entries.push(entry.clone());
        }
    }

    #[derive(Default)]
    struct CountingObserver {
        count: i32,
    }

    impl ThreadSafeObserver for CountingObserver {
        fn on_add_entry(&mut self, _entry: &NetLogEntry) {
            self.count += 1;
        }
    }

    /// Keeps the dictionary of each entry, as the logging observer does.
    #[derive(Default)]
    struct LoggingObserver {
        values: Vec<Dict>,
    }

    impl ThreadSafeObserver for LoggingObserver {
        fn on_add_entry(&mut self, entry: &NetLogEntry) {
            self.values.push(entry.to_dict());
        }
    }

    fn capture_mode_of(dict: &Dict) -> Option<i32> {
        dict.get("params")
            .and_then(Value::as_dict)
            .and_then(|params| params.get("capture_mode"))
            .and_then(Value::as_int)
    }

    fn shared<T: ThreadSafeObserver + 'static>(observer: T) -> Arc<Mutex<T>> {
        Arc::new(Mutex::new(observer))
    }

    #[test]
    fn strips_non_allowlisted_params_in_heavily_redacted_mode() {
        // Same as NetLogAddEntryTest, for AddGlobalEntry and AddEntry.
        for use_add_entry in [false, true] {
            let net_log = NetLog::new();
            let default_observer = shared(RecordingObserver::default());
            let redacted_observer = shared(RecordingObserver::default());
            net_log.add_observer(default_observer.clone(), NetLogCaptureMode::Default);
            net_log.add_observer(
                redacted_observer.clone(),
                NetLogCaptureMode::HeavilyRedacted,
            );

            let mut params = Dict::new();
            params.insert(
                "should_be_stripped".to_owned(),
                Value::String("should_be_stripped_value".to_owned()),
            );
            params.insert(
                "method".to_owned(),
                Value::String("method_value".to_owned()),
            );

            if use_add_entry {
                let source = NetLogSource::new(NetLogSourceType::None, net_log.next_id());
                net_log.add_entry_with_params(
                    NetLogEventType::Cancelled,
                    &source,
                    NetLogEventPhase::None,
                    || params.clone(),
                );
            } else {
                net_log.add_global_entry_with_capture_mode(NetLogEventType::Cancelled, |_| {
                    params.clone()
                });
            }

            let default_entries = default_observer
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            assert_eq!(default_entries.entries.len(), 1);
            assert_eq!(default_entries.entries[0].params, params);
            drop(default_entries);

            let redacted_entries = redacted_observer
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            assert_eq!(redacted_entries.entries.len(), 1);
            let mut expected = Dict::new();
            expected.insert(
                "method".to_owned(),
                Value::String("method_value".to_owned()),
            );
            assert_eq!(redacted_entries.entries[0].params, expected);
        }
    }

    #[test]
    fn capture_modes_give_each_observer_its_own_parameters() {
        // Same as NetLogTest.CaptureModes. The observer is attached with each
        // mode in turn.
        let net_log = NetLog::new();
        for mode in [
            NetLogCaptureMode::Default,
            NetLogCaptureMode::IncludeSensitive,
            NetLogCaptureMode::Everything,
        ] {
            let observer = shared(RecordingObserver::default());
            net_log.add_observer(observer.clone(), mode);
            net_log
                .add_global_entry_with_capture_mode(NetLogEventType::SocketAlive, |capture_mode| {
                    capture_mode_params(capture_mode)
                });

            let entries = observer.lock().unwrap_or_else(PoisonError::into_inner);
            assert_eq!(entries.entries.len(), 1);
            let entry = &entries.entries[0];
            assert_eq!(entry.r#type, NetLogEventType::SocketAlive);
            assert_eq!(entry.source.r#type, NetLogSourceType::None);
            assert_ne!(entry.source.id, NetLogSource::INVALID_ID);
            assert!(ticks_now() >= entry.source.start_time);
            assert_eq!(entry.phase, NetLogEventPhase::None);
            assert!(ticks_now() >= entry.time);
            assert_eq!(
                entry.params.get("capture_mode"),
                Some(&Value::Int(mode as i32))
            );
            drop(entries);
            assert!(net_log.remove_observer(&(observer as SharedObserver)));
        }
    }

    #[test]
    fn counting_observer_sees_events_from_many_threads() {
        // Same as NetLogTest.NetLogEventThreads.
        let net_log = NetLog::new();
        let observers: Vec<_> = (0..3)
            .map(|_| shared(CountingObserver::default()))
            .collect();
        for observer in &observers {
            net_log.add_observer(observer.clone(), NetLogCaptureMode::Everything);
        }

        thread::scope(|scope| {
            for _ in 0..THREADS {
                scope.spawn(|| {
                    for _ in 0..EVENTS {
                        add_event(&net_log);
                    }
                });
            }
        });

        let total_events = i32::try_from(THREADS * EVENTS).unwrap_or(i32::MAX);
        for observer in &observers {
            let count = observer
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .count;
            assert_eq!(count, total_events);
        }
    }

    #[test]
    fn add_and_remove_observer() {
        // Same as NetLogTest.NetLogAddRemoveObserver.
        let net_log = NetLog::new();
        let observer = shared(CountingObserver::default());
        let as_shared: SharedObserver = observer.clone();
        let count = || {
            observer
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .count
        };

        add_event(&net_log);
        assert_eq!(count(), 0);
        assert_eq!(net_log.observer_capture_mode(&as_shared), None);
        assert!(!net_log.is_capturing());

        net_log.add_observer(as_shared.clone(), NetLogCaptureMode::IncludeSensitive);
        assert!(net_log.is_capturing());
        assert!(net_log.has_observer(&as_shared));
        assert_eq!(
            net_log.observer_capture_mode(&as_shared),
            Some(NetLogCaptureMode::IncludeSensitive)
        );

        add_event(&net_log);
        assert_eq!(count(), 1);
        add_event(&net_log);
        assert_eq!(count(), 2);

        assert!(net_log.remove_observer(&as_shared));
        assert!(!net_log.has_observer(&as_shared));
        assert!(!net_log.is_capturing());

        add_event(&net_log);
        assert_eq!(count(), 2);

        net_log.add_observer(as_shared.clone(), NetLogCaptureMode::Everything);
        assert_eq!(
            net_log.observer_capture_mode(&as_shared),
            Some(NetLogCaptureMode::Everything)
        );
        assert!(net_log.is_capturing());

        add_event(&net_log);
        assert_eq!(count(), 3);
    }

    #[test]
    fn two_observers_get_their_own_capture_mode() {
        // Same as NetLogTest.NetLogTwoObservers.
        let net_log = NetLog::new();
        let first = shared(LoggingObserver::default());
        let second = shared(LoggingObserver::default());
        let first_shared: SharedObserver = first.clone();
        let second_shared: SharedObserver = second.clone();

        net_log.add_observer(first.clone(), NetLogCaptureMode::IncludeSensitive);
        assert!(net_log.has_observer(&first_shared));
        assert!(!net_log.has_observer(&second_shared));
        assert_eq!(
            net_log.observer_capture_mode(&first_shared),
            Some(NetLogCaptureMode::IncludeSensitive)
        );
        assert!(net_log.is_capturing());

        net_log.add_observer(second.clone(), NetLogCaptureMode::Everything);
        assert!(net_log.has_observer(&first_shared));
        assert!(net_log.has_observer(&second_shared));
        assert_eq!(
            net_log.observer_capture_mode(&second_shared),
            Some(NetLogCaptureMode::Everything)
        );
        assert!(net_log.is_capturing());

        add_event(&net_log);
        {
            let first_values = first.lock().unwrap_or_else(PoisonError::into_inner);
            assert_eq!(first_values.values.len(), 1);
            assert_eq!(
                capture_mode_of(&first_values.values[0]),
                Some(NetLogCaptureMode::IncludeSensitive as i32)
            );
        }
        {
            let second_values = second.lock().unwrap_or_else(PoisonError::into_inner);
            assert_eq!(second_values.values.len(), 1);
            assert_eq!(
                capture_mode_of(&second_values.values[0]),
                Some(NetLogCaptureMode::Everything as i32)
            );
        }

        assert!(net_log.remove_observer(&second_shared));
        assert!(!net_log.has_observer(&second_shared));
        assert!(net_log.has_observer(&first_shared));
        assert!(net_log.is_capturing());

        add_event(&net_log);
        assert_eq!(
            first
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .values
                .len(),
            2
        );
        assert_eq!(
            second
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .values
                .len(),
            1
        );

        assert!(net_log.remove_observer(&first_shared));
        assert!(!net_log.is_capturing());

        add_event(&net_log);
        assert_eq!(
            first
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .values
                .len(),
            2
        );
        assert_eq!(
            second
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .values
                .len(),
            1
        );
    }

    #[test]
    fn observers_can_be_added_and_removed_from_many_threads() {
        // Same as NetLogTest.NetLogAddRemoveObserverThreads.
        let net_log = NetLog::new();
        thread::scope(|scope| {
            for _ in 0..THREADS {
                scope.spawn(|| {
                    let observer = shared(CountingObserver::default());
                    let as_shared: SharedObserver = observer.clone();
                    for _ in 0..EVENTS {
                        assert!(!net_log.has_observer(&as_shared));
                        net_log
                            .add_observer(as_shared.clone(), NetLogCaptureMode::IncludeSensitive);
                        assert!(net_log.has_observer(&as_shared));
                        assert_eq!(
                            net_log.observer_capture_mode(&as_shared),
                            Some(NetLogCaptureMode::IncludeSensitive)
                        );
                        assert!(net_log.remove_observer(&as_shared));
                        assert!(!net_log.has_observer(&as_shared));
                    }
                });
            }
        });
        assert!(!net_log.is_capturing());
    }

    #[test]
    fn time_strings_are_decimal_milliseconds() {
        let ticks = TimeTicks::from_origin(chromium_base::time::TimeDelta::from_millis(1234));
        assert_eq!(NetLog::tick_count_to_string(ticks), "1234");
        assert_eq!(
            NetLog::event_phase_to_string(NetLogEventPhase::Begin),
            "PHASE_BEGIN"
        );
        assert_eq!(
            NetLog::source_type_to_string(NetLogSourceType::UrlRequest),
            "URL_REQUEST"
        );
    }

    #[test]
    fn event_types_and_source_types_map_to_their_values() {
        let event_types = NetLog::get_event_types_as_value();
        let Value::Dict(event_types) = event_types else {
            panic!("not a dictionary");
        };
        assert_eq!(event_types.get("CANCELLED"), Some(&Value::Int(0)));
        assert_eq!(event_types.len(), NetLogEventType::COUNT);

        let source_types = NetLog::get_source_types_as_value();
        let Value::Dict(source_types) = source_types else {
            panic!("not a dictionary");
        };
        assert_eq!(source_types.get("NONE"), Some(&Value::Int(0)));
        assert_eq!(source_types.len(), NetLogSourceType::COUNT);
    }

    #[test]
    fn source_ids_are_unique_and_not_zero() {
        let net_log = NetLog::new();
        let first = net_log.next_id();
        let second = net_log.next_id();
        assert_ne!(first, 0);
        assert!(first < second);
    }

    #[test]
    fn source_id_partition_starts_at_the_bottom_of_the_range() {
        let net_log = NetLog::new();
        net_log.initialize_source_id_partition();
        let first = net_log.next_id();
        assert_eq!(first, (i32::MIN + 1) as u32);
    }

    #[test]
    fn basic_global_events() {
        // Same as NetLogTest.BasicGlobalEvents. The C++ test uses mock time, so
        // here each time is checked to lie between the clock reads around it.
        let net_log = NetLog::new();
        let observer = shared(RecordingObserver::default());
        net_log.add_observer(observer.clone(), NetLogCaptureMode::Default);
        assert!(observer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entries
            .is_empty());

        let ticks0 = ticks_now();
        net_log.add_global_entry(NetLogEventType::Cancelled);
        let ticks1 = ticks_now();
        net_log.add_global_entry(NetLogEventType::Failed);
        let ticks2 = ticks_now();
        assert!(ticks0 <= ticks1);

        let entries: Vec<NetLogEntry> = observer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entries
            .clone();
        assert_eq!(entries.len(), 2);

        assert_eq!(entries[0].r#type, NetLogEventType::Cancelled);
        assert_eq!(entries[0].source.r#type, NetLogSourceType::None);
        assert_ne!(entries[0].source.id, NetLogSource::INVALID_ID);
        assert!(ticks0 <= entries[0].source.start_time);
        assert!(entries[0].source.start_time <= entries[0].time);
        assert_eq!(entries[0].phase, NetLogEventPhase::None);
        assert!(ticks0 <= entries[0].time && entries[0].time <= ticks1);
        assert!(!entries[0].has_params());

        assert_eq!(entries[1].r#type, NetLogEventType::Failed);
        assert_eq!(entries[1].source.r#type, NetLogSourceType::None);
        assert_ne!(entries[1].source.id, NetLogSource::INVALID_ID);
        assert!(entries[0].source.id < entries[1].source.id);
        assert!(ticks1 <= entries[1].source.start_time);
        assert_eq!(entries[1].phase, NetLogEventPhase::None);
        assert!(ticks1 <= entries[1].time && entries[1].time <= ticks2);
        assert!(!entries[1].has_params());
    }

    #[test]
    fn global_entry_with_string_params_has_the_string() {
        let net_log = NetLog::new();
        let observer = shared(RecordingObserver::default());
        net_log.add_observer(observer.clone(), NetLogCaptureMode::Default);
        net_log.add_global_entry_with_string_params(NetLogEventType::Failed, "name", "value");
        let entries = observer.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(entries.entries.len(), 1);
        assert_eq!(
            entries.entries[0].params.get("name"),
            Some(&Value::String("value".to_owned()))
        );
    }
}
