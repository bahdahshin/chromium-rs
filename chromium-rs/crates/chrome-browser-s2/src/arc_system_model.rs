// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/tracing/arc_system_model.h` and `.cc`.
//!
//! [`ArcSystemModel`] holds information about system activity and the threads
//! involved. The CPU events and value events come from `chrome-browser-s1`.

use chrome_browser_s1::arc_cpu_event::{
    load_all_cpu_events, serialize_all_cpu_events, AllCpuEvents,
};
use chrome_browser_s1::arc_value_event::{
    load_value_events, serialize_value_events, ArcValueEvent, ArcValueEventType, ValueEvents,
};
use chromium_base::strings::string_to_int;
use chromium_base::value::{Dict, Value};
use std::collections::BTreeMap;

const KEY_CPU: &str = "cpu";
const KEY_MEMORY: &str = "memory";
const KEY_NAME: &str = "name";
const KEY_PID: &str = "pid";
const KEY_THREADS: &str = "threads";

/// A thread of the system, with the name of its process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadInfo {
    /// Process id, or [`ArcSystemModel::UNKNOWN_PID`] if unknown.
    pub pid: i32,
    /// Name of the thread, in case the thread is the main thread of its
    /// process.
    pub name: String,
}

impl ThreadInfo {
    /// Creates a thread with the process id `pid` and the name `name`.
    pub fn new(pid: i32, name: &str) -> Self {
        Self {
            pid,
            name: name.to_string(),
        }
    }
}

impl Default for ThreadInfo {
    fn default() -> Self {
        Self {
            pid: ArcSystemModel::UNKNOWN_PID,
            name: String::new(),
        }
    }
}

/// Threads by thread id.
pub type ThreadMap = BTreeMap<i32, ThreadInfo>;

/// Information about system activity and the threads involved. System
/// activity includes CPU and memory events.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArcSystemModel {
    thread_map: ThreadMap,
    all_cpu_events: AllCpuEvents,
    // One list for all value event types. The C++ says that separate channels
    // per event type would be simpler and faster.
    memory_events: ValueEvents,
}

impl ArcSystemModel {
    /// The process id of a thread whose process is not known.
    pub const UNKNOWN_PID: i32 = -1;

    /// Creates an empty model.
    pub fn new() -> Self {
        Self::default()
    }

    /// Removes all threads and events.
    pub fn reset(&mut self) {
        self.thread_map.clear();
        self.all_cpu_events.clear();
        self.memory_events.clear();
    }

    /// Trims the model using `trim_timestamp`. Events before `trim_timestamp`
    /// are consolidated with their timestamps aligned to `trim_timestamp`.
    /// Events on or after `trim_timestamp` are left unchanged.
    pub fn trim(&mut self, trim_timestamp: u64) {
        for cpu_events in self.all_cpu_events.iter_mut() {
            if cpu_events.is_empty() {
                continue;
            }
            // The first event at or after the trim point.
            let mut cut = cpu_events.partition_point(|event| event.timestamp < trim_timestamp);
            if cut == 0 {
                // Nothing to trim.
                continue;
            }
            // Keep the last event of this CPU before the trim point, clamped to
            // `trim_timestamp`.
            let needs_clamp = match cpu_events.get(cut) {
                Some(event) => event.timestamp != trim_timestamp,
                None => true,
            };
            if needs_clamp {
                cut -= 1;
                if let Some(event) = cpu_events.get_mut(cut) {
                    event.timestamp = trim_timestamp;
                }
            }
            cpu_events.drain(..cut);
        }

        // The first event after the trim point. Events at the trim point are
        // before it.
        let cut = self
            .memory_events
            .partition_point(|event| event.timestamp <= trim_timestamp);

        // Keep the last event per type, which is moved to `trim_timestamp`.
        // The events are found from the latest one, so they are reversed.
        let mut reversed: ValueEvents = Vec::new();
        let mut trimmed_types: Vec<ArcValueEventType> = Vec::new();
        let before = self.memory_events.get(..cut).unwrap_or(&[]);
        for event in before.iter().rev() {
            if !trimmed_types.contains(&event.r#type) {
                reversed.push(ArcValueEvent {
                    timestamp: trim_timestamp,
                    ..*event
                });
                trimmed_types.push(event.r#type);
            }
        }
        let mut trimmed: ValueEvents = reversed.into_iter().rev().collect();
        trimmed.extend_from_slice(self.memory_events.get(cut..).unwrap_or(&[]));
        self.memory_events = trimmed;
    }

    /// Closes the range of each value event type, by extending the latest value
    /// of each type up to `max_timestamp`.
    pub fn close_range_for_value_events(&mut self, max_timestamp: u64) {
        // Keyed by the type number, so the types come in the order of the enum.
        let mut last_events: BTreeMap<i32, (ArcValueEventType, u64, i32)> = BTreeMap::new();
        for event in &self.memory_events {
            last_events.insert(
                event.r#type as i32,
                (event.r#type, event.timestamp, event.value),
            );
        }
        for (event_type, timestamp, value) in last_events.values() {
            if *timestamp < max_timestamp {
                self.memory_events.push(ArcValueEvent {
                    timestamp: max_timestamp,
                    r#type: *event_type,
                    value: *value,
                });
            }
        }
    }

    /// Copies the threads and events of `other`.
    pub fn copy_from(&mut self, other: &ArcSystemModel) {
        self.thread_map = other.thread_map.clone();
        self.all_cpu_events = other.all_cpu_events.clone();
        self.memory_events = other.memory_events.clone();
    }

    /// Serializes the model to a dictionary.
    pub fn serialize(&self) -> Dict {
        let mut result = Dict::new();
        result.insert(
            KEY_THREADS.to_string(),
            Value::Dict(serialize_threads(&self.thread_map)),
        );
        result.insert(
            KEY_CPU.to_string(),
            Value::List(serialize_all_cpu_events(&self.all_cpu_events)),
        );
        result.insert(
            KEY_MEMORY.to_string(),
            Value::List(serialize_value_events(&self.memory_events)),
        );
        result
    }

    /// Loads the model from `root`, which must be a dictionary. The events are
    /// added to the model. Returns false if the data is not valid.
    pub fn load(&mut self, root: Option<&Value>) -> bool {
        let Some(Value::Dict(root)) = root else {
            return false;
        };
        if !load_threads(root.get(KEY_THREADS), &mut self.thread_map) {
            return false;
        }
        if !load_all_cpu_events(root.get(KEY_CPU), &mut self.all_cpu_events) {
            return false;
        }
        if !load_value_events(root.get(KEY_MEMORY), &mut self.memory_events) {
            return false;
        }
        true
    }

    /// Threads by thread id.
    pub fn thread_map(&self) -> &ThreadMap {
        &self.thread_map
    }

    /// Threads by thread id, for changes.
    pub fn thread_map_mut(&mut self) -> &mut ThreadMap {
        &mut self.thread_map
    }

    /// CPU events of each CPU.
    pub fn all_cpu_events(&self) -> &AllCpuEvents {
        &self.all_cpu_events
    }

    /// CPU events of each CPU, for changes.
    pub fn all_cpu_events_mut(&mut self) -> &mut AllCpuEvents {
        &mut self.all_cpu_events
    }

    /// Memory and other value events.
    pub fn memory_events(&self) -> &ValueEvents {
        &self.memory_events
    }

    /// Memory and other value events, for changes.
    pub fn memory_events_mut(&mut self) -> &mut ValueEvents {
        &mut self.memory_events
    }
}

/// Serializes the threads. Each thread is a dictionary of its process id and its
/// name, and the key is the thread id.
fn serialize_threads(threads: &ThreadMap) -> Dict {
    let mut result = Dict::new();
    for (tid, thread_info) in threads {
        let mut entry = Dict::new();
        entry.insert(KEY_PID.to_string(), Value::Int(thread_info.pid));
        entry.insert(
            KEY_NAME.to_string(),
            Value::String(thread_info.name.clone()),
        );
        result.insert(tid.to_string(), Value::Dict(entry));
    }
    result
}

/// Loads the threads. Each entry is added as it is read, so the entries before
/// a bad one stay in `out_threads`.
fn load_threads(value: Option<&Value>, out_threads: &mut ThreadMap) -> bool {
    let Some(Value::Dict(threads)) = value else {
        return false;
    };
    for (key, entry) in threads {
        let Some(tid) = string_to_int::<i32>(key) else {
            return false;
        };
        let Value::Dict(entry) = entry else {
            return false;
        };
        let Some(name) = entry.get(KEY_NAME).and_then(Value::as_str) else {
            return false;
        };
        let Some(pid) = entry.get(KEY_PID).and_then(Value::as_int) else {
            return false;
        };
        out_threads.insert(tid, ThreadInfo::new(pid, name));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s1::arc_cpu_event::{add_all_cpu_event, ArcCpuEventType};

    #[test]
    fn trim_by_timestamp_cpu() {
        let mut model = ArcSystemModel::new();

        let trim_timestamp: u64 = 25;
        let idle_tid: u32 = 0;
        let non_idle_tid: u32 = 100;

        // Second event is before `trim_timestamp`. First event is discarded,
        // second is preserved with its timestamp clamped to `trim_timestamp`.
        add_all_cpu_event(
            model.all_cpu_events_mut(),
            0,
            10,
            ArcCpuEventType::IdleIn,
            idle_tid,
        );
        add_all_cpu_event(
            model.all_cpu_events_mut(),
            0,
            20,
            ArcCpuEventType::WakeUp,
            non_idle_tid,
        );
        add_all_cpu_event(
            model.all_cpu_events_mut(),
            0,
            30,
            ArcCpuEventType::IdleOut,
            idle_tid,
        );

        // All events are after `trim_timestamp`. Everything is preserved.
        add_all_cpu_event(
            model.all_cpu_events_mut(),
            1,
            32,
            ArcCpuEventType::IdleIn,
            idle_tid,
        );
        add_all_cpu_event(
            model.all_cpu_events_mut(),
            1,
            42,
            ArcCpuEventType::WakeUp,
            non_idle_tid,
        );
        add_all_cpu_event(
            model.all_cpu_events_mut(),
            1,
            52,
            ArcCpuEventType::IdleOut,
            idle_tid,
        );

        // Second event is exactly on `trim_timestamp`. First event is discarded.
        add_all_cpu_event(
            model.all_cpu_events_mut(),
            2,
            15,
            ArcCpuEventType::IdleIn,
            idle_tid,
        );
        add_all_cpu_event(
            model.all_cpu_events_mut(),
            2,
            25,
            ArcCpuEventType::WakeUp,
            non_idle_tid,
        );
        add_all_cpu_event(
            model.all_cpu_events_mut(),
            2,
            35,
            ArcCpuEventType::IdleOut,
            idle_tid,
        );

        // All events are before `trim_timestamp`. The last one is preserved
        // with its timestamp clamped to `trim_timestamp`.
        add_all_cpu_event(
            model.all_cpu_events_mut(),
            3,
            10,
            ArcCpuEventType::IdleIn,
            idle_tid,
        );
        add_all_cpu_event(
            model.all_cpu_events_mut(),
            3,
            15,
            ArcCpuEventType::WakeUp,
            non_idle_tid,
        );
        add_all_cpu_event(
            model.all_cpu_events_mut(),
            3,
            20,
            ArcCpuEventType::IdleOut,
            idle_tid,
        );

        model.trim(trim_timestamp);

        let all = model.all_cpu_events();
        assert_eq!(all.len(), 4);
        let cpu_events_0 = &all[0];
        let cpu_events_1 = &all[1];
        let cpu_events_2 = &all[2];
        let cpu_events_3 = &all[3];

        assert_eq!(cpu_events_0.len(), 2);
        assert_eq!(cpu_events_0[0].r#type, ArcCpuEventType::WakeUp);
        assert_eq!(cpu_events_0[0].timestamp, trim_timestamp);

        assert_eq!(cpu_events_1.len(), 3);
        assert_eq!(cpu_events_1[0].r#type, ArcCpuEventType::IdleIn);
        assert_eq!(cpu_events_1[0].timestamp, 32);

        assert_eq!(cpu_events_2.len(), 2);
        assert_eq!(cpu_events_2[0].r#type, ArcCpuEventType::WakeUp);
        assert_eq!(cpu_events_2[0].timestamp, trim_timestamp);

        assert_eq!(cpu_events_3.len(), 1);
        assert_eq!(cpu_events_3[0].r#type, ArcCpuEventType::IdleOut);
        assert_eq!(cpu_events_3[0].timestamp, trim_timestamp);
    }

    #[test]
    fn trim_by_timestamp_memory() {
        let mut model = ArcSystemModel::new();

        let trim_timestamp: u64 = 25;
        let ev = |timestamp: u64, event_type: ArcValueEventType, value: i32| {
            ArcValueEvent::new(timestamp as i64, event_type, value)
        };

        // The first of each type is clamped to `trim_timestamp`.
        model
            .memory_events_mut()
            .push(ev(0, ArcValueEventType::MemTotal, 100));
        model
            .memory_events_mut()
            .push(ev(0, ArcValueEventType::MemUsed, 20));
        model
            .memory_events_mut()
            .push(ev(0, ArcValueEventType::SwapRead, 0));

        model
            .memory_events_mut()
            .push(ev(10, ArcValueEventType::SwapRead, 1));
        model
            .memory_events_mut()
            .push(ev(20, ArcValueEventType::SwapRead, 2));

        // The second MemUsed is exactly on `trim_timestamp`. The first MemUsed
        // is discarded.
        model
            .memory_events_mut()
            .push(ev(25, ArcValueEventType::MemUsed, 30));

        // Of three SwapRead before, two are discarded and the third is clamped.
        model
            .memory_events_mut()
            .push(ev(30, ArcValueEventType::SwapRead, 3));
        model
            .memory_events_mut()
            .push(ev(40, ArcValueEventType::SwapRead, 4));

        model
            .memory_events_mut()
            .push(ev(50, ArcValueEventType::MemTotal, 100));
        model
            .memory_events_mut()
            .push(ev(50, ArcValueEventType::MemUsed, 40));
        model
            .memory_events_mut()
            .push(ev(50, ArcValueEventType::SwapRead, 5));

        assert_eq!(model.memory_events().len(), 11);

        model.trim(trim_timestamp);

        let events = model.memory_events();
        assert_eq!(events.len(), 8);
        assert_eq!(
            events.first(),
            Some(&ev(trim_timestamp, ArcValueEventType::MemTotal, 100))
        );
        assert_eq!(
            events.get(1),
            Some(&ev(trim_timestamp, ArcValueEventType::SwapRead, 2))
        );
        assert_eq!(
            events.get(2),
            Some(&ev(trim_timestamp, ArcValueEventType::MemUsed, 30))
        );
        assert_eq!(events.get(3), Some(&ev(30, ArcValueEventType::SwapRead, 3)));
        assert_eq!(events.get(4), Some(&ev(40, ArcValueEventType::SwapRead, 4)));
        assert_eq!(
            events.get(5),
            Some(&ev(50, ArcValueEventType::MemTotal, 100))
        );
        assert_eq!(events.get(6), Some(&ev(50, ArcValueEventType::MemUsed, 40)));
        assert_eq!(events.get(7), Some(&ev(50, ArcValueEventType::SwapRead, 5)));
    }

    #[test]
    fn close_range() {
        let mut model = ArcSystemModel::new();

        model
            .memory_events_mut()
            .push(ArcValueEvent::new(0, ArcValueEventType::GpuFrequency, 100));
        model.memory_events_mut().push(ArcValueEvent::new(
            0,
            ArcValueEventType::CpuTemperature,
            20,
        ));
        model.memory_events_mut().push(ArcValueEvent::new(
            100,
            ArcValueEventType::GpuFrequency,
            150,
        ));
        model.memory_events_mut().push(ArcValueEvent::new(
            200,
            ArcValueEventType::CpuTemperature,
            50,
        ));

        assert_eq!(model.memory_events().len(), 4);

        model.close_range_for_value_events(200);

        // GpuFrequency is extended. CpuTemperature is already at 200.
        assert_eq!(model.memory_events().len(), 5);
        assert_eq!(
            model.memory_events().last(),
            Some(&ArcValueEvent::new(
                200,
                ArcValueEventType::GpuFrequency,
                150
            ))
        );
    }

    #[test]
    fn serialize_and_load_round_trip() {
        let mut model = ArcSystemModel::new();
        model
            .thread_map_mut()
            .insert(12, ThreadInfo::new(7, "main"));
        add_all_cpu_event(
            model.all_cpu_events_mut(),
            0,
            5,
            ArcCpuEventType::WakeUp,
            12,
        );
        model
            .memory_events_mut()
            .push(ArcValueEvent::new(5, ArcValueEventType::MemUsed, 9));

        let serialized = model.serialize();
        let mut restored = ArcSystemModel::new();
        assert!(restored.load(Some(&Value::Dict(serialized))));
        assert_eq!(restored, model);
    }

    #[test]
    fn load_rejects_bad_threads() {
        let mut threads = Dict::new();
        let mut entry = Dict::new();
        entry.insert("pid".to_string(), Value::Int(1));
        threads.insert("not-a-number".to_string(), Value::Dict(entry));
        let mut root = Dict::new();
        root.insert("threads".to_string(), Value::Dict(threads));
        root.insert("cpu".to_string(), Value::List(Vec::new()));
        root.insert("memory".to_string(), Value::List(Vec::new()));

        let mut model = ArcSystemModel::new();
        assert!(!model.load(Some(&Value::Dict(root))));
        assert!(!model.load(None));
        assert!(!model.load(Some(&Value::Int(1))));
    }

    #[test]
    fn copy_from_copies_everything() {
        let mut source = ArcSystemModel::new();
        source.thread_map_mut().insert(1, ThreadInfo::new(2, "t"));
        source
            .memory_events_mut()
            .push(ArcValueEvent::new(3, ArcValueEventType::MemTotal, 4));

        let mut target = ArcSystemModel::new();
        target.copy_from(&source);
        assert_eq!(target, source);

        target.reset();
        assert_ne!(target, source);
        assert!(target.thread_map().is_empty());
        assert!(target.memory_events().is_empty());
    }
}
