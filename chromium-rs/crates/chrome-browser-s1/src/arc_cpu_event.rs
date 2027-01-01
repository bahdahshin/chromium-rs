// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/tracing/arc_cpu_event.h` and `.cc`.
//!
//! The C++ `ArcCpuEvent::Type` is [`ArcCpuEventType`] here. The `LOG(ERROR)`
//! messages of the C++ are not written.

use chromium_base::value::{List, Value};
use std::fmt;

/// The kind of a CPU event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArcCpuEventType {
    /// CPU is in idle state.
    IdleIn = 0,
    /// CPU is no longer in idle state.
    IdleOut = 1,
    /// Wake up with a task.
    WakeUp = 2,
    /// Task is started on CPU.
    Active = 3,
}

impl ArcCpuEventType {
    fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::IdleIn),
            1 => Some(Self::IdleOut),
            2 => Some(Self::WakeUp),
            3 => Some(Self::Active),
            _ => None,
        }
    }
}

/// Prints the number of the type, as the C++ `operator<<` does.
impl fmt::Display for ArcCpuEventType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", *self as i32)
    }
}

/// Keeps information about CPU event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArcCpuEvent {
    pub timestamp: u64,
    pub r#type: ArcCpuEventType,
    pub tid: u32,
}

impl ArcCpuEvent {
    pub fn new(timestamp: u64, r#type: ArcCpuEventType, tid: u32) -> Self {
        Self {
            timestamp,
            r#type,
            tid,
        }
    }
}

/// The events of one CPU.
pub type CpuEvents = Vec<ArcCpuEvent>;

/// Represents CPU events for all CPUs in the system. CPUs id is in the range
/// 0..N and corresponds to the index in `AllCpuEvents`, N is CPU count - 1.
pub type AllCpuEvents = Vec<CpuEvents>;

/// Helper that adds CPU event into `cpu_events`. Returns true in case event was
/// created and added or false if it breaks any constraint.
pub fn add_cpu_event(
    cpu_events: &mut CpuEvents,
    timestamp: u64,
    r#type: ArcCpuEventType,
    tid: u32,
) -> bool {
    // Base validation.
    match r#type {
        ArcCpuEventType::IdleIn | ArcCpuEventType::IdleOut => {
            if tid != 0 {
                return false;
            }
        }
        ArcCpuEventType::WakeUp => {
            if tid == 0 {
                return false;
            }
        }
        ArcCpuEventType::Active => {}
    }

    let Some(last) = cpu_events.last().copied() else {
        cpu_events.push(ArcCpuEvent::new(timestamp, r#type, tid));
        return true;
    };

    // Verify new event relative to the last event.
    if last.timestamp > timestamp {
        return false;
    }

    // Check transitions from->to.
    let allowed = match last.r#type {
        ArcCpuEventType::IdleIn => {
            matches!(r#type, ArcCpuEventType::IdleOut | ArcCpuEventType::WakeUp)
        }
        ArcCpuEventType::IdleOut => matches!(
            r#type,
            ArcCpuEventType::IdleIn | ArcCpuEventType::WakeUp | ArcCpuEventType::Active
        ),
        ArcCpuEventType::WakeUp => true,
        ArcCpuEventType::Active => matches!(
            r#type,
            ArcCpuEventType::IdleIn | ArcCpuEventType::WakeUp | ArcCpuEventType::Active
        ),
    };
    if !allowed {
        return false;
    }

    cpu_events.push(ArcCpuEvent::new(timestamp, r#type, tid));
    true
}

/// Helper that adds next CPU event to `all_cpu_events`. If needed new entry
/// `CpuEvents` is allocated for `cpu_id`. Returns true in case event was
/// created and added or false if it breaks any constraint.
///
/// The list is extended to `cpu_id + 1` entries even when the event is then
/// refused, as in C++. If that allocation fails, the list is left as it was
/// and the function returns false.
pub fn add_all_cpu_event(
    all_cpu_events: &mut AllCpuEvents,
    cpu_id: u32,
    timestamp: u64,
    r#type: ArcCpuEventType,
    tid: u32,
) -> bool {
    let Ok(index) = usize::try_from(cpu_id) else {
        return false;
    };
    let Some(size) = index.checked_add(1) else {
        return false;
    };
    if all_cpu_events.len() < size {
        let additional = size - all_cpu_events.len();
        if all_cpu_events.try_reserve_exact(additional).is_err() {
            return false;
        }
        all_cpu_events.resize_with(size, Vec::new);
    }
    let Some(cpu_events) = all_cpu_events.get_mut(index) else {
        return false;
    };
    add_cpu_event(cpu_events, timestamp, r#type, tid)
}

fn serialize_cpu_event(event: &ArcCpuEvent) -> List {
    vec![
        Value::Int(event.r#type as i32),
        Value::Double(event.timestamp as f64),
        Value::Int(event.tid as i32),
    ]
}

/// Serializes CPU events into a list. Each event is a list of its type, its
/// timestamp and its tid.
pub fn serialize_cpu_events(cpu_events: &[ArcCpuEvent]) -> List {
    cpu_events
        .iter()
        .map(|event| Value::List(serialize_cpu_event(event)))
        .collect()
}

/// Serializes all CPU events into a list of [`serialize_cpu_events`] lists.
pub fn serialize_all_cpu_events(all_cpu_events: &[CpuEvents]) -> List {
    all_cpu_events
        .iter()
        .map(|cpu_events| Value::List(serialize_cpu_events(cpu_events)))
        .collect()
}

/// Loads CPU events from `value`. Returns true in case CPU events were loaded
/// successfully. The events are added to `cpu_events` one by one, so when
/// loading fails the events before the bad entry stay in `cpu_events`.
pub fn load_cpu_events(value: Option<&Value>, cpu_events: &mut CpuEvents) -> bool {
    let Some(Value::List(entries)) = value else {
        return false;
    };
    let mut previous_timestamp: u64 = 0;
    for entry in entries {
        let Value::List(fields) = entry else {
            return false;
        };
        if fields.len() != 3 {
            return false;
        }
        let Some(Value::Int(type_value)) = fields.first() else {
            return false;
        };
        let Some(event_type) = ArcCpuEventType::from_i32(*type_value) else {
            return false;
        };
        let Some(raw_timestamp) = fields.get(1).and_then(Value::as_double) else {
            return false;
        };
        // A negative or very large timestamp is converted with `as`, which
        // saturates.
        let timestamp = raw_timestamp as u64;
        if timestamp < previous_timestamp {
            return false;
        }
        let Some(Value::Int(tid)) = fields.get(2) else {
            return false;
        };
        cpu_events.push(ArcCpuEvent::new(timestamp, event_type, *tid as u32));
        previous_timestamp = timestamp;
    }
    true
}

/// Loads all CPU events from `value`, which is a list of
/// [`serialize_cpu_events`] lists. Returns true in case CPU events were loaded
/// successfully.
pub fn load_all_cpu_events(value: Option<&Value>, all_cpu_events: &mut AllCpuEvents) -> bool {
    let Some(Value::List(entries)) = value else {
        return false;
    };
    for entry in entries {
        let mut cpu_events = CpuEvents::new();
        if !load_cpu_events(Some(entry), &mut cpu_events) {
            return false;
        }
        all_cpu_events.push(cpu_events);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    type Type = ArcCpuEventType;

    fn check_transition(from_type: Type, from_tid: u32, to_type: Type, to_tid: u32) -> bool {
        let mut cpu_events = CpuEvents::new();
        let added = add_cpu_event(
            &mut cpu_events,
            1000, /* timestamp */
            from_type,
            from_tid,
        );
        assert!(added);
        assert_eq!(cpu_events.len(), 1);
        if !add_cpu_event(&mut cpu_events, 1001 /* timestamp */, to_type, to_tid) {
            assert_eq!(cpu_events.len(), 1);
            return false;
        }
        assert_eq!(cpu_events.len(), 2);
        true
    }

    #[test]
    fn generic() {
        let idle_tid = 0;
        let real_tid = 1;
        let mut all_cpu_events = AllCpuEvents::new();
        assert!(add_all_cpu_event(
            &mut all_cpu_events,
            3,    /* cpu_id */
            1000, /* timestamp */
            Type::IdleIn,
            idle_tid
        ));
        assert_eq!(all_cpu_events.len(), 4);
        assert_eq!(all_cpu_events.first().map(Vec::len), Some(0));
        assert_eq!(all_cpu_events.get(1).map(Vec::len), Some(0));
        assert_eq!(all_cpu_events.get(2).map(Vec::len), Some(0));
        assert_eq!(all_cpu_events.get(3).map(Vec::len), Some(1));

        // Timestamp is before but this is separate CPU events band.
        assert!(add_all_cpu_event(
            &mut all_cpu_events,
            0,   /* cpu_id */
            999, /* timestamp */
            Type::IdleIn,
            idle_tid
        ));
        assert_eq!(all_cpu_events.len(), 4);
        assert_eq!(all_cpu_events.first().map(Vec::len), Some(1));
        assert_eq!(all_cpu_events.get(1).map(Vec::len), Some(0));
        assert_eq!(all_cpu_events.get(2).map(Vec::len), Some(0));
        assert_eq!(all_cpu_events.get(3).map(Vec::len), Some(1));

        // Broken timestamp.
        assert!(!add_all_cpu_event(
            &mut all_cpu_events,
            0,   /* cpu_id */
            998, /* timestamp */
            Type::IdleOut,
            idle_tid
        ));

        // Validate transitions.
        assert!(!check_transition(
            Type::IdleIn,
            idle_tid,
            Type::IdleIn,
            idle_tid
        ));
        assert!(check_transition(
            Type::IdleIn,
            idle_tid,
            Type::IdleOut,
            idle_tid
        ));
        assert!(check_transition(
            Type::IdleIn,
            idle_tid,
            Type::WakeUp,
            real_tid
        ));
        assert!(!check_transition(
            Type::IdleIn,
            idle_tid,
            Type::Active,
            real_tid
        ));
        assert!(check_transition(
            Type::IdleOut,
            idle_tid,
            Type::IdleIn,
            idle_tid
        ));
        assert!(!check_transition(
            Type::IdleOut,
            idle_tid,
            Type::IdleOut,
            idle_tid
        ));
        assert!(check_transition(
            Type::IdleOut,
            idle_tid,
            Type::WakeUp,
            real_tid
        ));
        assert!(check_transition(
            Type::IdleOut,
            idle_tid,
            Type::Active,
            real_tid
        ));
        assert!(check_transition(
            Type::WakeUp,
            real_tid,
            Type::IdleIn,
            idle_tid
        ));
        assert!(check_transition(
            Type::WakeUp,
            real_tid,
            Type::IdleOut,
            idle_tid
        ));
        assert!(check_transition(
            Type::WakeUp,
            real_tid,
            Type::WakeUp,
            real_tid
        ));
        assert!(check_transition(
            Type::WakeUp,
            real_tid,
            Type::Active,
            real_tid
        ));
        assert!(check_transition(
            Type::Active,
            real_tid,
            Type::IdleIn,
            idle_tid
        ));
        assert!(!check_transition(
            Type::Active,
            real_tid,
            Type::IdleOut,
            idle_tid
        ));
        assert!(check_transition(
            Type::Active,
            real_tid,
            Type::WakeUp,
            real_tid
        ));
        assert!(check_transition(
            Type::Active,
            real_tid,
            Type::Active,
            real_tid
        ));

        // tid is not idle for idle events.
        assert!(!check_transition(
            Type::IdleIn,
            idle_tid,
            Type::IdleOut,
            real_tid
        ));
        assert!(!check_transition(
            Type::IdleOut,
            idle_tid,
            Type::IdleIn,
            real_tid
        ));

        // tid is idle for wake-up event.
        assert!(!check_transition(
            Type::IdleIn,
            idle_tid,
            Type::WakeUp,
            idle_tid
        ));
    }

    #[test]
    fn refused_event_still_extends_the_list() {
        let mut all_cpu_events = AllCpuEvents::new();
        assert!(!add_all_cpu_event(
            &mut all_cpu_events,
            1,
            5,
            Type::WakeUp,
            0
        ));
        assert_eq!(all_cpu_events.len(), 2);
        assert!(all_cpu_events.iter().all(Vec::is_empty));
    }

    #[test]
    fn serialize_and_load_round_trip() {
        let events = vec![
            ArcCpuEvent::new(100, Type::IdleIn, 0),
            ArcCpuEvent::new(200, Type::WakeUp, 7),
            ArcCpuEvent::new(300, Type::Active, 7),
        ];
        let value = Value::List(serialize_cpu_events(&events));
        let mut loaded = CpuEvents::new();
        assert!(load_cpu_events(Some(&value), &mut loaded));
        assert_eq!(loaded, events);

        let all = vec![events.clone(), CpuEvents::new()];
        let all_value = Value::List(serialize_all_cpu_events(&all));
        let mut loaded_all = AllCpuEvents::new();
        assert!(load_all_cpu_events(Some(&all_value), &mut loaded_all));
        assert_eq!(loaded_all, all);
    }

    #[test]
    fn serialized_entries_are_type_timestamp_tid() {
        let events = vec![ArcCpuEvent::new(42, Type::Active, 9)];
        assert_eq!(
            serialize_cpu_events(&events),
            vec![Value::List(vec![
                Value::Int(3),
                Value::Double(42.0),
                Value::Int(9),
            ])]
        );
    }

    #[test]
    fn load_accepts_whole_number_timestamps() {
        let value = Value::List(vec![Value::List(vec![
            Value::Int(0),
            Value::Int(55),
            Value::Int(0),
        ])]);
        let mut loaded = CpuEvents::new();
        assert!(load_cpu_events(Some(&value), &mut loaded));
        assert_eq!(loaded, vec![ArcCpuEvent::new(55, Type::IdleIn, 0)]);
    }

    #[test]
    fn load_rejects_malformed_input() {
        let entry = |t: Value, ts: Value, tid: Value| Value::List(vec![t, ts, tid]);
        let cases = [
            Value::Null,
            Value::List(vec![Value::Int(0)]),
            Value::List(vec![Value::List(vec![Value::Int(0), Value::Int(1)])]),
            Value::List(vec![entry(Value::Int(4), Value::Int(1), Value::Int(0))]),
            Value::List(vec![entry(
                Value::Double(0.0),
                Value::Int(1),
                Value::Int(0),
            )]),
            Value::List(vec![entry(
                Value::Int(0),
                Value::String("1".into()),
                Value::Int(0),
            )]),
            Value::List(vec![entry(
                Value::Int(0),
                Value::Int(1),
                Value::Double(0.0),
            )]),
        ];
        for case in &cases {
            let mut loaded = CpuEvents::new();
            assert!(!load_cpu_events(Some(case), &mut loaded), "{case:?}");
            assert!(loaded.is_empty());
        }
        let mut loaded = CpuEvents::new();
        assert!(!load_cpu_events(None, &mut loaded));
    }

    #[test]
    fn load_rejects_decreasing_timestamps_and_keeps_the_earlier_events() {
        let value = Value::List(vec![
            entry_value(0, 10, 0),
            entry_value(3, 20, 5),
            entry_value(0, 15, 0),
        ]);
        let mut loaded = CpuEvents::new();
        assert!(!load_cpu_events(Some(&value), &mut loaded));
        assert_eq!(
            loaded,
            vec![
                ArcCpuEvent::new(10, Type::IdleIn, 0),
                ArcCpuEvent::new(20, Type::Active, 5),
            ]
        );
    }

    #[test]
    fn load_all_keeps_the_lists_before_a_bad_one() {
        let value = Value::List(vec![
            Value::List(vec![entry_value(0, 1, 0)]),
            Value::List(vec![entry_value(9, 1, 0)]),
        ]);
        let mut loaded = AllCpuEvents::new();
        assert!(!load_all_cpu_events(Some(&value), &mut loaded));
        assert_eq!(loaded, vec![vec![ArcCpuEvent::new(1, Type::IdleIn, 0)]]);
    }

    #[test]
    fn type_prints_its_number() {
        assert_eq!(Type::IdleIn.to_string(), "0");
        assert_eq!(Type::Active.to_string(), "3");
    }

    fn entry_value(event_type: i32, timestamp: i32, tid: i32) -> Value {
        Value::List(vec![
            Value::Int(event_type),
            Value::Int(timestamp),
            Value::Int(tid),
        ])
    }
}
