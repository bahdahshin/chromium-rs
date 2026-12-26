// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/structured/event.{h,cc}`.
//!
//! The builder classes that the C++ code generates from `structured.xml` are
//! not here. Clients can build an [`Event`] directly.

use std::collections::BTreeMap;

use chromium_base::time::TimeDelta;
use chromium_base::token::SystemRandom;
use chromium_base::value::Value;

use crate::base_uuid::generate_random_v4_lowercase;

/// `Event::MetricType`: the kind of a metric. Each kind has one value type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetricType {
    /// A hash, as a string.
    Hmac = 0,
    /// An int64, encoded as a string, since there is no 64-bit `base::Value`.
    Long = 1,
    /// An int. Used for enums.
    Int = 2,
    /// A double.
    Double = 3,
    /// A string.
    RawString = 4,
    /// A bool.
    Boolean = 5,
}

/// `Event::MetricValue`: a value and its type.
///
/// The C++ field `type` is named `metric_type` here, because `type` is a
/// keyword in Rust.
#[derive(Clone, Debug, PartialEq)]
pub struct MetricValue {
    pub metric_type: MetricType,
    pub value: Value,
}

/// `Event::EventSequenceMetadata`: the data of an event that is part of a
/// sequence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventSequenceMetadata {
    /// The reset counter, used for sequencing events across resets.
    pub reset_counter: i32,
    /// A random UUID version 4 for every event. It has no timestamp.
    pub event_unique_id: String,
}

impl EventSequenceMetadata {
    /// Creates the metadata with a new random `event_unique_id`, from the same
    /// kind of randomness as `base::Uuid::GenerateRandomV4()`.
    pub fn new(reset_counter: i32) -> Self {
        Self {
            reset_counter,
            event_unique_id: generate_random_v4_lowercase(&SystemRandom),
        }
    }
}

/// `metrics::structured::Event`: an event to be recorded, with its metrics.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    project_name: String,
    event_name: String,
    /// Sorted by name, as the C++ `std::map` is.
    metric_values: BTreeMap<String, MetricValue>,
    /// System uptime for which the event was recorded.
    recorded_time_since_boot: Option<TimeDelta>,
    event_sequence_metadata: Option<EventSequenceMetadata>,
    /// Whether the event is part of a sequence.
    is_event_sequence: bool,
}

impl Event {
    /// `Event::Event(project_name, event_name)`: an event that is not part of a
    /// sequence.
    pub fn new(project_name: &str, event_name: &str) -> Self {
        Self::new_with_sequence(project_name, event_name, false)
    }

    /// `Event::Event(project_name, event_name, is_event_sequence)`.
    pub fn new_with_sequence(
        project_name: &str,
        event_name: &str,
        is_event_sequence: bool,
    ) -> Self {
        Self {
            project_name: project_name.to_owned(),
            event_name: event_name.to_owned(),
            is_event_sequence,
            ..Self::default()
        }
    }

    /// `Event::IsEventSequenceType`.
    pub fn is_event_sequence_type(&self) -> bool {
        self.is_event_sequence
    }

    /// `Event::AddMetric`: adds a metric unless one with the same name exists.
    /// Returns false, and adds nothing, if `value` does not have the type that
    /// `metric_type` needs, or if the name is already used.
    pub fn add_metric(&mut self, metric_name: &str, metric_type: MetricType, value: Value) -> bool {
        let valid = match metric_type {
            MetricType::Hmac | MetricType::Long | MetricType::RawString => {
                matches!(value, Value::String(_))
            }
            MetricType::Int => matches!(value, Value::Int(_)),
            MetricType::Double => matches!(value, Value::Double(_)),
            MetricType::Boolean => matches!(value, Value::Bool(_)),
        };
        if !valid {
            return false;
        }
        if self.metric_values.contains_key(metric_name) {
            return false;
        }
        self.metric_values
            .insert(metric_name.to_owned(), MetricValue { metric_type, value });
        true
    }

    /// `Event::SetEventSequenceMetadata`. The C++ comment says this does
    /// nothing for an event that is not a sequence, but the code sets the
    /// metadata in every case. This port does the same.
    pub fn set_event_sequence_metadata(&mut self, event_sequence_metadata: EventSequenceMetadata) {
        self.event_sequence_metadata = Some(event_sequence_metadata);
    }

    /// `Event::SetRecordedTimeSinceBoot`: sets the system uptime.
    pub fn set_recorded_time_since_boot(&mut self, recorded_time_since_boot: TimeDelta) {
        self.recorded_time_since_boot = Some(recorded_time_since_boot);
    }

    /// `Event::project_name`.
    pub fn project_name(&self) -> &str {
        &self.project_name
    }

    /// `Event::event_name`.
    pub fn event_name(&self) -> &str {
        &self.event_name
    }

    /// `Event::is_event_sequence`.
    pub fn is_event_sequence(&self) -> bool {
        self.is_event_sequence
    }

    /// `Event::metric_values`.
    pub fn metric_values(&self) -> &BTreeMap<String, MetricValue> {
        &self.metric_values
    }

    /// `Event::has_system_uptime`.
    pub fn has_system_uptime(&self) -> bool {
        self.recorded_time_since_boot.is_some()
    }

    /// `Event::recorded_time_since_boot`.
    ///
    /// # Panics
    ///
    /// Panics if the uptime has not been set, as the C++ `CHECK` does.
    pub fn recorded_time_since_boot(&self) -> TimeDelta {
        match self.recorded_time_since_boot {
            Some(uptime) => uptime,
            None => panic!("recorded_time_since_boot is not set"),
        }
    }

    /// `Event::event_sequence_metadata`.
    ///
    /// # Panics
    ///
    /// Panics if the metadata has not been set, as the C++ `CHECK` does.
    pub fn event_sequence_metadata(&self) -> &EventSequenceMetadata {
        match &self.event_sequence_metadata {
            Some(metadata) => metadata,
            None => panic!("event_sequence_metadata is not set"),
        }
    }
}
