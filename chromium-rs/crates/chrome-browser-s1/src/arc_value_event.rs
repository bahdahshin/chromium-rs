// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/tracing/arc_value_event.h` and `.cc`.
//!
//! The C++ `ArcValueEvent::Type` is [`ArcValueEventType`] here. The C++
//! `operator<<` prints the number of the type, and [`fmt::Display`] does the
//! same.

use chromium_base::value::{List, Value};
use std::fmt;

/// The kind of a value event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArcValueEventType {
    MemTotal = 0,
    MemUsed = 1,
    SwapRead = 2,
    SwapWrite = 3,
    SwapWait = 4,
    GemObjects = 5,
    GemSize = 6,
    GpuFrequency = 7,
    CpuTemperature = 8,
    CpuFrequency = 9,
    CpuPower = 10,
    GpuPower = 11,
    MemoryPower = 12,
    PackagePowerConstraint = 13,
    WakenessfullMode = 14,
    ThrottlingMode = 15,
}

impl ArcValueEventType {
    /// The type for a number read from stored data. The last two types are not
    /// accepted when loading, as in C++.
    fn loadable(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::MemTotal),
            1 => Some(Self::MemUsed),
            2 => Some(Self::SwapRead),
            3 => Some(Self::SwapWrite),
            4 => Some(Self::SwapWait),
            5 => Some(Self::GemObjects),
            6 => Some(Self::GemSize),
            7 => Some(Self::GpuFrequency),
            8 => Some(Self::CpuTemperature),
            9 => Some(Self::CpuFrequency),
            10 => Some(Self::CpuPower),
            11 => Some(Self::GpuPower),
            12 => Some(Self::MemoryPower),
            13 => Some(Self::PackagePowerConstraint),
            _ => None,
        }
    }
}

/// Prints the number of the type, as the C++ `operator<<` does.
impl fmt::Display for ArcValueEventType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", *self as i32)
    }
}

/// Tracing event with a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArcValueEvent {
    pub timestamp: u64,
    pub r#type: ArcValueEventType,
    /// The units depend on the type:
    /// - `MemTotal`, `MemUsed`: kb.
    /// - `SwapRead`, `SwapWrite`: number of sectors.
    /// - `SwapWait`: milliseconds.
    /// - `GemObjects`: number of objects.
    /// - `GemSize`: kb.
    /// - `GpuFrequency`: mhz.
    /// - `CpuTemperature`: celsius * 1000.
    /// - `CpuFrequency`: khz.
    /// - `CpuPower`, `GpuPower`, `MemoryPower`, `PackagePowerConstraint`:
    ///   milli-watts.
    pub value: i32,
}

impl ArcValueEvent {
    /// Creates an event. A negative timestamp is stored as its two's complement
    /// value, as the C++ constructor converts it.
    pub fn new(timestamp: i64, r#type: ArcValueEventType, value: i32) -> Self {
        Self {
            timestamp: timestamp as u64,
            r#type,
            value,
        }
    }
}

/// A list of value events.
pub type ValueEvents = Vec<ArcValueEvent>;

/// Serializes value events into a list. Each event is a list of its type, its
/// timestamp and its value.
pub fn serialize_value_events(value_events: &[ArcValueEvent]) -> List {
    value_events
        .iter()
        .map(|event| {
            Value::List(vec![
                Value::Int(event.r#type as i32),
                Value::Double(event.timestamp as f64),
                Value::Int(event.value),
            ])
        })
        .collect()
}

/// Loads value events from `value`. Returns true in case value events were
/// loaded successfully. The events are added to `value_events` one by one, so
/// when loading fails the events before the bad entry stay in `value_events`.
pub fn load_value_events(value: Option<&Value>, value_events: &mut ValueEvents) -> bool {
    let Some(Value::List(entries)) = value else {
        return false;
    };
    let mut previous_timestamp: i64 = 0;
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
        let Some(event_type) = ArcValueEventType::loadable(*type_value) else {
            return false;
        };
        let Some(raw_timestamp) = fields.get(1).and_then(Value::as_double) else {
            return false;
        };
        // A negative or very large timestamp is converted with `as`, which
        // saturates.
        let timestamp = raw_timestamp as i64;
        if timestamp < previous_timestamp {
            return false;
        }
        let Some(Value::Int(value_number)) = fields.get(2) else {
            return false;
        };
        value_events.push(ArcValueEvent::new(timestamp, event_type, *value_number));
        previous_timestamp = timestamp;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    type Type = ArcValueEventType;

    #[test]
    fn serialize() {
        let events = vec![
            ArcValueEvent::new(100, Type::MemTotal, 10),
            ArcValueEvent::new(101, Type::MemUsed, 20),
            ArcValueEvent::new(102, Type::SwapRead, 30),
            ArcValueEvent::new(103, Type::SwapWrite, 40),
            ArcValueEvent::new(104, Type::SwapWait, 50),
        ];
        let value = Value::List(serialize_value_events(&events));
        let mut loaded_events = ValueEvents::new();
        assert!(load_value_events(Some(&value), &mut loaded_events));
        assert_eq!(events, loaded_events);
    }

    #[test]
    fn serialized_entries_are_type_timestamp_value() {
        let events = vec![ArcValueEvent::new(7, Type::CpuPower, -3)];
        assert_eq!(
            serialize_value_events(&events),
            vec![Value::List(vec![
                Value::Int(10),
                Value::Double(7.0),
                Value::Int(-3),
            ])]
        );
    }

    #[test]
    fn load_rejects_types_that_are_not_stored() {
        for number in [14, 15, -1, 16] {
            let value = Value::List(vec![entry_value(number, 1, 1)]);
            let mut loaded = ValueEvents::new();
            assert!(!load_value_events(Some(&value), &mut loaded), "{number}");
            assert!(loaded.is_empty());
        }
    }

    #[test]
    fn load_rejects_malformed_input() {
        let cases = [
            Value::Null,
            Value::List(vec![Value::List(vec![Value::Int(0)])]),
            Value::List(vec![Value::List(vec![
                Value::Int(0),
                Value::Int(1),
                Value::Int(1),
                Value::Int(1),
            ])]),
            Value::List(vec![Value::List(vec![
                Value::Double(0.0),
                Value::Int(1),
                Value::Int(1),
            ])]),
            Value::List(vec![Value::List(vec![
                Value::Int(0),
                Value::Bool(true),
                Value::Int(1),
            ])]),
            Value::List(vec![Value::List(vec![
                Value::Int(0),
                Value::Int(1),
                Value::Double(1.0),
            ])]),
        ];
        for case in &cases {
            let mut loaded = ValueEvents::new();
            assert!(!load_value_events(Some(case), &mut loaded), "{case:?}");
            assert!(loaded.is_empty());
        }
        let mut loaded = ValueEvents::new();
        assert!(!load_value_events(None, &mut loaded));
    }

    #[test]
    fn load_rejects_decreasing_timestamps() {
        let value = Value::List(vec![entry_value(1, 50, 1), entry_value(1, 49, 2)]);
        let mut loaded = ValueEvents::new();
        assert!(!load_value_events(Some(&value), &mut loaded));
        assert_eq!(loaded, vec![ArcValueEvent::new(50, Type::MemUsed, 1)]);
    }

    #[test]
    fn type_prints_its_number() {
        assert_eq!(Type::MemTotal.to_string(), "0");
        assert_eq!(Type::ThrottlingMode.to_string(), "15");
    }

    fn entry_value(event_type: i32, timestamp: i32, value: i32) -> Value {
        Value::List(vec![
            Value::Int(event_type),
            Value::Int(timestamp),
            Value::Int(value),
        ])
    }
}
