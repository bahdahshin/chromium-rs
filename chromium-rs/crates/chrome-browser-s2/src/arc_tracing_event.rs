// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/tracing/arc_tracing_event.h` and `.cc`.
//!
//! [`ArcTracingEvent`] wraps a [`Dict`] that holds one trace event, and keeps
//! the child events in a tree.
//!
//! The `TRACE_EVENT_PHASE_*` values are the letters of the Trace Event Format.
//! The C++ defines them in `base/trace_event/common/trace_event_common.h`,
//! which is not in the source tree used for this port, so they were not
//! compared with that header.

use chromium_base::value::{Dict, Value};
use std::fmt::{self, Write};

const KEY_ARGUMENTS: &str = "args";
const KEY_DURATION: &str = "dur";
const KEY_CATEGORY: &str = "cat";
const KEY_ID: &str = "id";
const KEY_ID2: &str = "id2";
const KEY_LOCAL: &str = "local";
const KEY_NAME: &str = "name";
const KEY_PID: &str = "pid";
const KEY_PHASE: &str = "ph";
const KEY_TID: &str = "tid";
const KEY_TIMESTAMP: &str = "ts";

const TRACE_EVENT_PHASE_COMPLETE: u8 = b'X';
const TRACE_EVENT_PHASE_COUNTER: u8 = b'C';
const TRACE_EVENT_PHASE_INSTANT: u8 = b'I';
const TRACE_EVENT_PHASE_METADATA: u8 = b'M';
const TRACE_EVENT_PHASE_ASYNC_BEGIN: u8 = b'S';
const TRACE_EVENT_PHASE_ASYNC_STEP_INTO: u8 = b'T';
const TRACE_EVENT_PHASE_ASYNC_END: u8 = b'F';

fn get_integer_from_dictionary(dictionary: Option<&Dict>, name: &str, default_value: i32) -> i32 {
    dictionary
        .and_then(|dict| dict.get(name))
        .and_then(Value::as_int)
        .unwrap_or(default_value)
}

/// `FindDouble` also accepts whole numbers, so `as_double` is enough.
fn get_double_from_dictionary(dictionary: Option<&Dict>, name: &str, default_value: f64) -> f64 {
    dictionary
        .and_then(|dict| dict.get(name))
        .and_then(Value::as_double)
        .unwrap_or(default_value)
}

fn get_string_from_dictionary(
    dictionary: Option<&Dict>,
    name: &str,
    default_value: &str,
) -> String {
    dictionary
        .and_then(|dict| dict.get(name))
        .and_then(Value::as_str)
        .unwrap_or(default_value)
        .to_string()
}

/// Formats a double as `printf("%f")` does: six decimals.
fn format_f6(value: f64) -> String {
    if value.is_nan() {
        "nan".to_string()
    } else if value.is_infinite() {
        if value < 0.0 { "-inf" } else { "inf" }.to_string()
    } else {
        format!("{value:.6}")
    }
}

/// Position of another event relative to an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    /// Event is before the compared event.
    Before,
    /// Event is inside the compared event.
    Inside,
    /// Event is after the compared event.
    After,
    /// Event overlaps with the compared event.
    Overlap,
}

/// A wrapper over a [`Dict`] that is used to represent a trace event.
/// Events are hierarchical and can contain children. The setters convert
/// system trace events that are not dictionary based to the common format.
#[derive(Debug)]
pub struct ArcTracingEvent {
    children: Vec<ArcTracingEvent>,
    dictionary: Dict,
}

impl ArcTracingEvent {
    /// Creates an event from its dictionary.
    pub fn new(dictionary: Dict) -> Self {
        Self {
            children: Vec::new(),
            dictionary,
        }
    }

    fn dict(&self) -> Option<&Dict> {
        Some(&self.dictionary)
    }

    /// Gets process id of the event. Returns 0 if not set.
    pub fn get_pid(&self) -> i32 {
        get_integer_from_dictionary(self.dict(), KEY_PID, 0)
    }

    /// Sets process id of the event.
    pub fn set_pid(&mut self, pid: i32) {
        self.dictionary.insert(KEY_PID.to_string(), Value::Int(pid));
    }

    /// Gets thread id of the event. Returns 0 if not set.
    pub fn get_tid(&self) -> i32 {
        get_integer_from_dictionary(self.dict(), KEY_TID, 0)
    }

    /// Sets thread id of the event.
    pub fn set_tid(&mut self, tid: i32) {
        self.dictionary.insert(KEY_TID.to_string(), Value::Int(tid));
    }

    /// Gets id of the group of events. Returns an empty string if not set.
    /// The `id` string is used first. Otherwise the `local` string in the
    /// `id2` dictionary is used.
    pub fn get_id(&self) -> String {
        if let Some(id) = self.dictionary.get(KEY_ID).and_then(Value::as_str) {
            return id.to_string();
        }
        match self.dictionary.get(KEY_ID2).and_then(Value::as_dict) {
            Some(id2) => get_string_from_dictionary(Some(id2), KEY_LOCAL, ""),
            None => String::new(),
        }
    }

    /// Sets id of the event.
    pub fn set_id(&mut self, id: &str) {
        self.dictionary
            .insert(KEY_ID.to_string(), Value::String(id.to_string()));
    }

    /// Gets category of the event. Returns an empty string if not set.
    pub fn get_category(&self) -> String {
        get_string_from_dictionary(self.dict(), KEY_CATEGORY, "")
    }

    /// Sets category of the event.
    pub fn set_category(&mut self, category: &str) {
        self.dictionary.insert(
            KEY_CATEGORY.to_string(),
            Value::String(category.to_string()),
        );
    }

    /// Gets name of the event. Returns an empty string if not set.
    pub fn get_name(&self) -> String {
        get_string_from_dictionary(self.dict(), KEY_NAME, "")
    }

    /// Sets name of the event.
    pub fn set_name(&mut self, name: &str) {
        self.dictionary
            .insert(KEY_NAME.to_string(), Value::String(name.to_string()));
    }

    /// Gets phase of the event, as a byte. Returns 0 if not set, or if the
    /// phase is not exactly one byte long.
    pub fn get_phase(&self) -> u8 {
        let phase = get_string_from_dictionary(self.dict(), KEY_PHASE, "");
        match phase.as_bytes() {
            [only] => *only,
            _ => 0,
        }
    }

    /// Sets phase of the event. A phase above 127 is stored as the character
    /// of that code point, encoded in UTF-8.
    pub fn set_phase(&mut self, phase: u8) {
        self.dictionary.insert(
            KEY_PHASE.to_string(),
            Value::String(char::from(phase).to_string()),
        );
    }

    /// Gets timestamp of the start of the event. Returns 0 if not set.
    pub fn get_timestamp(&self) -> u64 {
        get_double_from_dictionary(self.dict(), KEY_TIMESTAMP, 0.0) as u64
    }

    /// Sets timestamp of the start of the event.
    pub fn set_timestamp(&mut self, timestamp: u64) {
        self.dictionary
            .insert(KEY_TIMESTAMP.to_string(), Value::Double(timestamp as f64));
    }

    /// Gets duration of the event. Returns 0 if not set. It is optional for
    /// some events.
    pub fn get_duration(&self) -> u64 {
        get_double_from_dictionary(self.dict(), KEY_DURATION, 0.0) as u64
    }

    /// Sets duration of the event.
    pub fn set_duration(&mut self, duration: u64) {
        self.dictionary
            .insert(KEY_DURATION.to_string(), Value::Double(duration as f64));
    }

    /// Gets timestamp of the end of the event. The sum wraps.
    pub fn get_end_timestamp(&self) -> u64 {
        self.get_timestamp().wrapping_add(self.get_duration())
    }

    /// Returns the event as a [`Dict`].
    pub fn get_dictionary(&self) -> &Dict {
        &self.dictionary
    }

    /// Returns the arguments of the event, if there are any.
    pub fn get_args(&self) -> Option<&Dict> {
        self.dictionary.get(KEY_ARGUMENTS).and_then(Value::as_dict)
    }

    /// Gets argument as string. Returns `default_value` if not found.
    pub fn get_arg_as_string(&self, name: &str, default_value: &str) -> String {
        get_string_from_dictionary(self.get_args(), name, default_value)
    }

    /// Gets argument as integer. Returns `default_value` if not found.
    pub fn get_arg_as_integer(&self, name: &str, default_value: i32) -> i32 {
        get_integer_from_dictionary(self.get_args(), name, default_value)
    }

    /// Gets argument as double. Returns `default_value` if not found.
    pub fn get_arg_as_double(&self, name: &str, default_value: f64) -> f64 {
        get_double_from_dictionary(self.get_args(), name, default_value)
    }

    /// Classifies the position of `other` relative to this event. The
    /// timestamps are read as signed 64-bit numbers, and sums wrap.
    pub fn classify_position_of(&self, other: &ArcTracingEvent) -> Position {
        let this_start = self.get_timestamp() as i64;
        let this_end = this_start.wrapping_add(self.get_duration() as i64);
        let other_start = other.get_timestamp() as i64;
        let other_end = other_start.wrapping_add(other.get_duration() as i64);
        if this_start <= other_start && this_end >= other_end {
            return Position::Inside;
        }
        if this_end <= other_start {
            return Position::After;
        }
        if other_end <= this_start {
            return Position::Before;
        }
        Position::Overlap
    }

    /// Recursively adds a child event. If the child is not inside this event,
    /// the child is dropped and false is returned. A child is appended to the
    /// end of the children, or to the last child that it is not after.
    pub fn append_child(&mut self, child: ArcTracingEvent) -> bool {
        if self.classify_position_of(&child) != Position::Inside {
            return false;
        }
        let descend = match self.children.last() {
            Some(last) => last.classify_position_of(&child) != Position::After,
            None => false,
        };
        if descend {
            if let Some(last) = self.children.last_mut() {
                return last.append_child(child);
            }
        }
        self.children.push(child);
        true
    }

    /// Validates that the event contains correct information.
    pub fn validate(&self) -> bool {
        let name = self.get_name();
        if self.get_category().is_empty() || name.is_empty() {
            return false;
        }
        if name == "ActiveProcesses" {
            // Does not have pid or tid, so will not pass the checks below.
            return true;
        }
        if self.get_pid() == 0 {
            return false;
        }
        match self.get_phase() {
            TRACE_EVENT_PHASE_COMPLETE | TRACE_EVENT_PHASE_COUNTER | TRACE_EVENT_PHASE_INSTANT => {
                self.get_tid() != 0
            }
            TRACE_EVENT_PHASE_METADATA => true,
            TRACE_EVENT_PHASE_ASYNC_BEGIN
            | TRACE_EVENT_PHASE_ASYNC_END
            | TRACE_EVENT_PHASE_ASYNC_STEP_INTO => self.get_tid() != 0 && !self.get_id().is_empty(),
            _ => false,
        }
    }

    /// Returns the string representation of the event: the fields separated by
    /// `|`, then the arguments.
    pub fn to_string_repr(&self) -> String {
        let mut result = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}",
            self.get_pid(),
            self.get_tid(),
            self.get_timestamp() as i64,
            self.get_duration() as i64,
            char::from(self.get_phase()),
            self.get_category(),
            self.get_name(),
            self.get_id(),
        );
        if let Some(args) = self.get_args() {
            let mut first_arg = true;
            for (key, value) in args {
                if first_arg {
                    result.push('|');
                    first_arg = false;
                } else {
                    result.push(',');
                }
                match value {
                    Value::String(text) => {
                        let _ = write!(result, "{key}={text}");
                    }
                    Value::Int(number) => {
                        let _ = write!(result, "{key}={number}");
                    }
                    Value::Double(number) => {
                        let _ = write!(result, "{key}={}", format_f6(*number));
                    }
                    _ => {
                        let _ = write!(result, "{key}=?");
                    }
                }
            }
        }
        result
    }

    /// Writes this event and its children to `stream`. Each line starts with
    /// `prefix`, and the children are indented by two more spaces.
    pub fn dump(&self, prefix: &str, stream: &mut dyn Write) -> fmt::Result {
        writeln!(stream, "{prefix}{}", self.to_string_repr())?;
        let child_prefix = format!("{prefix}  ");
        for child in &self.children {
            child.dump(&child_prefix, stream)?;
        }
        Ok(())
    }

    /// The child events, in order.
    pub fn children(&self) -> &[ArcTracingEvent] {
        &self.children
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds an event with a category, a name, a phase, a pid and a tid.
    fn event(name: &str, phase: u8, pid: i32, tid: i32) -> ArcTracingEvent {
        let mut event = ArcTracingEvent::new(Dict::new());
        event.set_category("cat");
        event.set_name(name);
        event.set_phase(phase);
        event.set_pid(pid);
        event.set_tid(tid);
        event
    }

    fn timed(start: u64, duration: u64) -> ArcTracingEvent {
        let mut event = event("name", TRACE_EVENT_PHASE_COMPLETE, 1, 1);
        event.set_timestamp(start);
        event.set_duration(duration);
        event
    }

    #[test]
    fn getters_default_to_empty_values() {
        let event = ArcTracingEvent::new(Dict::new());
        assert_eq!(event.get_pid(), 0);
        assert_eq!(event.get_tid(), 0);
        assert_eq!(event.get_id(), "");
        assert_eq!(event.get_category(), "");
        assert_eq!(event.get_name(), "");
        assert_eq!(event.get_phase(), 0);
        assert_eq!(event.get_timestamp(), 0);
        assert_eq!(event.get_duration(), 0);
        assert_eq!(event.get_end_timestamp(), 0);
        assert!(event.get_args().is_none());
    }

    #[test]
    fn setters_are_read_back() {
        let mut event = ArcTracingEvent::new(Dict::new());
        event.set_pid(10);
        event.set_tid(20);
        event.set_id("id1");
        event.set_category("c");
        event.set_name("n");
        event.set_phase(b'X');
        event.set_timestamp(100);
        event.set_duration(50);
        assert_eq!(event.get_pid(), 10);
        assert_eq!(event.get_tid(), 20);
        assert_eq!(event.get_id(), "id1");
        assert_eq!(event.get_category(), "c");
        assert_eq!(event.get_name(), "n");
        assert_eq!(event.get_phase(), b'X');
        assert_eq!(event.get_timestamp(), 100);
        assert_eq!(event.get_duration(), 50);
        assert_eq!(event.get_end_timestamp(), 150);
    }

    #[test]
    fn id_falls_back_to_id2_local() {
        let mut id2 = Dict::new();
        id2.insert("local".to_string(), Value::String("local-id".to_string()));
        let mut dict = Dict::new();
        dict.insert("id2".to_string(), Value::Dict(id2));
        let event = ArcTracingEvent::new(dict);
        assert_eq!(event.get_id(), "local-id");

        // A non-string id is not used, and the id2 dictionary is read.
        let mut dict = Dict::new();
        dict.insert("id".to_string(), Value::Int(3));
        let event = ArcTracingEvent::new(dict);
        assert_eq!(event.get_id(), "");
    }

    #[test]
    fn phase_must_be_one_byte() {
        let mut dict = Dict::new();
        dict.insert("ph".to_string(), Value::String("XY".to_string()));
        assert_eq!(ArcTracingEvent::new(dict).get_phase(), 0);
    }

    #[test]
    fn timestamp_accepts_whole_numbers() {
        let mut dict = Dict::new();
        dict.insert("ts".to_string(), Value::Int(42));
        dict.insert("dur".to_string(), Value::Int(8));
        let event = ArcTracingEvent::new(dict);
        assert_eq!(event.get_timestamp(), 42);
        assert_eq!(event.get_duration(), 8);
    }

    #[test]
    fn arguments_are_read_with_defaults() {
        let mut args = Dict::new();
        args.insert("s".to_string(), Value::String("text".to_string()));
        args.insert("i".to_string(), Value::Int(7));
        args.insert("d".to_string(), Value::Double(1.5));
        let mut dict = Dict::new();
        dict.insert("args".to_string(), Value::Dict(args));
        let event = ArcTracingEvent::new(dict);
        assert_eq!(event.get_arg_as_string("s", "x"), "text");
        assert_eq!(event.get_arg_as_string("missing", "x"), "x");
        assert_eq!(event.get_arg_as_integer("i", 0), 7);
        assert_eq!(event.get_arg_as_integer("missing", -1), -1);
        assert_eq!(event.get_arg_as_double("d", 0.0), 1.5);
        assert_eq!(event.get_arg_as_double("i", 0.0), 7.0);
    }

    #[test]
    fn classify_position() {
        let outer = timed(100, 100);
        assert_eq!(
            outer.classify_position_of(&timed(120, 10)),
            Position::Inside
        );
        assert_eq!(outer.classify_position_of(&timed(200, 10)), Position::After);
        assert_eq!(outer.classify_position_of(&timed(10, 10)), Position::Before);
        assert_eq!(
            outer.classify_position_of(&timed(150, 100)),
            Position::Overlap
        );
        // The same interval is inside.
        assert_eq!(
            outer.classify_position_of(&timed(100, 100)),
            Position::Inside
        );
    }

    #[test]
    fn append_child_keeps_the_tree() {
        let mut root = timed(0, 1000);
        assert!(root.append_child(timed(100, 100)));
        // Outside the root is refused.
        assert!(!root.append_child(timed(2000, 10)));
        // Goes below the first child, which contains it.
        assert!(root.append_child(timed(120, 10)));
        // After the first child, so it becomes a second child.
        assert!(root.append_child(timed(300, 10)));

        assert_eq!(root.children().len(), 2);
        let first = root.children().first().expect("first child");
        assert_eq!(first.children().len(), 1);
        assert_eq!(
            first.children().first().map(|c| c.get_timestamp()),
            Some(120)
        );
        assert_eq!(root.children().get(1).map(|c| c.get_timestamp()), Some(300));
    }

    #[test]
    fn validate_checks_phase_and_ids() {
        // Needs a category and a name.
        assert!(!ArcTracingEvent::new(Dict::new()).validate());
        assert!(!event("", TRACE_EVENT_PHASE_COMPLETE, 1, 1).validate());

        assert!(event("n", TRACE_EVENT_PHASE_COMPLETE, 1, 1).validate());
        assert!(!event("n", TRACE_EVENT_PHASE_COMPLETE, 1, 0).validate());
        assert!(!event("n", TRACE_EVENT_PHASE_COMPLETE, 0, 1).validate());
        assert!(event("n", TRACE_EVENT_PHASE_METADATA, 1, 0).validate());

        let mut async_event = event("n", TRACE_EVENT_PHASE_ASYNC_BEGIN, 1, 1);
        assert!(!async_event.validate());
        async_event.set_id("x");
        assert!(async_event.validate());

        assert!(!event("n", b'?', 1, 1).validate());

        // ActiveProcesses is accepted without pid or tid.
        let mut active = ArcTracingEvent::new(Dict::new());
        active.set_category("c");
        active.set_name("ActiveProcesses");
        assert!(active.validate());
    }

    #[test]
    fn to_string_lists_fields_and_arguments() {
        let mut event = event("name", TRACE_EVENT_PHASE_COMPLETE, 1, 2);
        event.set_timestamp(10);
        event.set_duration(5);
        assert_eq!(event.to_string_repr(), "1|2|10|5|X|cat|name|");

        let mut args = Dict::new();
        args.insert("a".to_string(), Value::Int(3));
        args.insert("b".to_string(), Value::Double(0.5));
        args.insert("c".to_string(), Value::String("t".to_string()));
        args.insert("d".to_string(), Value::Bool(true));
        event
            .dictionary
            .insert("args".to_string(), Value::Dict(args));
        assert_eq!(
            event.to_string_repr(),
            "1|2|10|5|X|cat|name||a=3,b=0.500000,c=t,d=?"
        );
    }

    #[test]
    fn dump_indents_children() {
        let mut root = timed(0, 100);
        assert!(root.append_child(timed(10, 10)));
        let mut out = String::new();
        root.dump("", &mut out).expect("write to string");
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines.first().copied(), Some("1|1|0|100|X|cat|name|"));
        assert_eq!(lines.get(1).copied(), Some("  1|1|10|10|X|cat|name|"));
    }
}
