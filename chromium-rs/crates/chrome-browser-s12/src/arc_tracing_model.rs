// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/tracing/arc_tracing_model.{h,cc}`.
//!
//! The model is built from the output of Chrome tracing (`chrome://tracing`)
//! and from the systrace text of the kernel. Events are kept by thread, or by
//! group for the asynchronous events.
//!
//! `std::sort` is replaced by a stable sort, so events that compare equal keep
//! their input order. The C++ order of such events is not specified.
//!
//! The C++ keeps the schedwakeup format flags as function statics for the whole
//! process. Here they belong to each model, so a model never depends on what
//! another model parsed before.
//!
//! Text that the C++ keeps as bytes is read from the trace as bytes. Names and
//! ids that are kept as `String` are converted with `from_utf8_lossy`.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;

use chrome_browser_s1::arc_cpu_event::{add_all_cpu_event, AllCpuEvents, ArcCpuEventType};
use chrome_browser_s1::arc_value_event::{ArcValueEvent, ArcValueEventType, ValueEvents};
use chrome_browser_s11::arc_tracing_event_matcher::ArcTracingEventMatcher;
use chrome_browser_s2::arc_system_model::{ArcSystemModel, ThreadInfo};
use chrome_browser_s2::arc_tracing_event::{ArcTracingEvent, Position};
use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::value::{Dict, JsonOptions, List, Value};

// The trace event phases, as letters of the Trace Event Format.
const TRACE_EVENT_PHASE_BEGIN: u8 = b'B';
const TRACE_EVENT_PHASE_END: u8 = b'E';
const TRACE_EVENT_PHASE_COMPLETE: u8 = b'X';
const TRACE_EVENT_PHASE_INSTANT: u8 = b'I';
const TRACE_EVENT_PHASE_COUNTER: u8 = b'C';
const TRACE_EVENT_PHASE_METADATA: u8 = b'M';
const TRACE_EVENT_PHASE_ASYNC_BEGIN: u8 = b'S';
const TRACE_EVENT_PHASE_ASYNC_STEP_INTO: u8 = b'T';
const TRACE_EVENT_PHASE_ASYNC_END: u8 = b'F';

const ANDROID_CATEGORY: &str = "android";
const TRACING_MARK_WRITE: &[u8] = b": tracing_mark_write: ";
const CPU_IDLE: &[u8] = b": cpu_idle: ";
const INTEL_GPU_FREQ_CHANGE: &[u8] = b": intel_gpu_freq_change: ";
const MSM_GPU_FREQ_CHANGE: &[u8] = b": msm_gpu_freq_change: ";
const SCHED_WAKE_UP: &[u8] = b": sched_wakeup: ";
const SCHED_SWITCH: &[u8] = b": sched_switch: ";
const TRACE_EVENT_CLOCK_SYNC: &[u8] = b"trace_event_clock_sync: ";

/// The column where the PID of a systrace line starts, as in the C++ kernel
/// trace format.
const PID_POSITION: usize = 16;

/// The events of a model: owned, as a tree through `children`.
pub type TracingEvents = Vec<ArcTracingEvent>;

/// Event references that a query returns.
pub type TracingEventPtrs<'a> = Vec<&'a ArcTracingEvent>;

/// The value of a position that `std::string::npos` stands for.
const NPOS: usize = usize::MAX;

/// Which kernel formats of `sched_wakeup` are still tried. In the C++ a format
/// that does not parse once is never tried again.
#[derive(Clone, Copy, Debug)]
struct SchedWakeUpFormats {
    three_fields: bool,
    four_fields: bool,
}

impl Default for SchedWakeUpFormats {
    fn default() -> Self {
        SchedWakeUpFormats {
            three_fields: true,
            four_fields: true,
        }
    }
}

/// `GraphicsEventsContext`: the state of the systrace conversion.
#[derive(Default)]
struct GraphicsEventsContext {
    /// The converted events, in order of creation. A pair of `B` and `E`
    /// events becomes one completed event, `X`. The stacks hold indexes into
    /// this vector.
    converted_events: TracingEvents,
    per_thread_pending_events_stack: BTreeMap<u32, Vec<usize>>,
    pending_asynchronous_events: BTreeMap<(u8, Vec<u8>), ArcTracingEvent>,
}

/// The byte at `pos`, or 0 at and after the end, as C++ reads the terminating
/// NUL of a string.
fn byte_at(bytes: &[u8], pos: usize) -> u8 {
    bytes.get(pos).copied().unwrap_or(0)
}

/// Whether `bytes` has `pattern` at `pos`, as `strncmp` would say.
fn starts_at(bytes: &[u8], pos: usize, pattern: &[u8]) -> bool {
    bytes
        .get(pos..)
        .is_some_and(|rest| rest.starts_with(pattern))
}

/// `std::string::find(c, from)`.
fn find_byte(bytes: &[u8], from: usize, needle: u8) -> Option<usize> {
    let rest = bytes.get(from..)?;
    rest.iter().position(|&b| b == needle).map(|i| i + from)
}

/// `strstr` of `pattern` in `bytes`.
fn find_subslice(bytes: &[u8], pattern: &[u8]) -> Option<usize> {
    bytes
        .windows(pattern.len())
        .position(|window| window == pattern)
}

/// `ParseUint32(str, pos, end_char, &res)`: parses the digits at `pos` after
/// spaces. Returns the position after the digits, and the value. Returns `None`
/// where the C++ returns `npos`. Stops at `end_char`, or at the end of the text
/// when `end_char` is 0. The overflow check is the one of the C++, in `u32`.
fn parse_uint32(bytes: &[u8], mut pos: usize, end_char: u8) -> Option<(usize, u32)> {
    let len = bytes.len();
    let mut res: u32 = 0;
    loop {
        if byte_at(bytes, pos) != b' ' {
            break;
        }
        pos += 1;
        if pos == len {
            return None;
        }
    }
    loop {
        let c = byte_at(bytes, pos);
        if !c.is_ascii_digit() {
            return None;
        }
        let prev = res;
        let digit = u32::from(c) - u32::from(b'0');
        res = prev.wrapping_mul(10).wrapping_add(digit);
        // The check of the C++: (res - c + '0') / 10 must give back prev.
        let back = res.wrapping_sub(u32::from(c)).wrapping_add(u32::from(b'0')) / 10;
        if prev != back {
            return None; // overflow
        }
        pos += 1;
        if pos == len || byte_at(bytes, pos) == end_char {
            break;
        }
    }
    Some((pos, res))
}

/// The whitespace of `isspace` in the C locale.
fn is_c_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

/// Reads the values of one `sscanf` format, with only literal text, spaces and
/// `%u` or `%d` conversions. Each method returns `None` where `sscanf` stops.
struct Scanner<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Scanner<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Scanner { bytes, pos: 0 }
    }

    /// A space in a format: zero or more whitespace characters.
    fn skip_spaces(&mut self) {
        while self.bytes.get(self.pos).is_some_and(|&b| is_c_space(b)) {
            self.pos += 1;
        }
    }

    /// Literal text of a format.
    fn literal(&mut self, text: &[u8]) -> Option<()> {
        let end = self.pos.checked_add(text.len())?;
        if self.bytes.get(self.pos..end)? != text {
            return None;
        }
        self.pos = end;
        Some(())
    }

    /// The sign and the magnitude of a number. Saturates at `u64::MAX`.
    fn number(&mut self) -> Option<(bool, u64)> {
        self.skip_spaces();
        let mut negative = false;
        match self.bytes.get(self.pos) {
            Some(b'-') => {
                negative = true;
                self.pos += 1;
            }
            Some(b'+') => self.pos += 1,
            _ => {}
        }
        let start = self.pos;
        let mut magnitude: u64 = 0;
        while let Some(&b) = self.bytes.get(self.pos) {
            if !b.is_ascii_digit() {
                break;
            }
            magnitude = magnitude
                .saturating_mul(10)
                .saturating_add(u64::from(b - b'0'));
            self.pos += 1;
        }
        if self.pos == start {
            return None;
        }
        Some((negative, magnitude))
    }

    /// `%u` into a `uint32_t`.
    fn u32(&mut self) -> Option<u32> {
        let (negative, magnitude) = self.number()?;
        let value = if negative {
            magnitude.wrapping_neg()
        } else {
            magnitude
        };
        Some(value as u32)
    }

    /// `%d` into an `int`, kept as the 32 bits of the C++ value.
    fn i32(&mut self) -> Option<i32> {
        let (negative, magnitude) = self.number()?;
        let too_big = magnitude > i64::MAX as u64;
        let value: i64 = match (negative, too_big) {
            (false, true) => i64::MAX,
            (false, false) => magnitude as i64,
            (true, true) => i64::MIN,
            (true, false) => -(magnitude as i64),
        };
        Some(value as i32)
    }
}

/// `sscanf(s, "state=%u cpu_id=%u", ...)`.
fn scan_cpu_idle(text: &[u8]) -> Option<(u32, u32)> {
    let mut s = Scanner::new(text);
    s.literal(b"state=")?;
    let state = s.u32()?;
    s.skip_spaces();
    s.literal(b"cpu_id=")?;
    let cpu_id = s.u32()?;
    Some((state, cpu_id))
}

/// `sscanf(s, " pid=%u prio=%u target_cpu=%u", ...)`: returns the PID, the
/// priority and the CPU.
fn scan_sched_wakeup_three(text: &[u8]) -> Option<(u32, u32, u32)> {
    let mut s = Scanner::new(text);
    s.skip_spaces();
    s.literal(b"pid=")?;
    let pid = s.u32()?;
    s.skip_spaces();
    s.literal(b"prio=")?;
    let prio = s.u32()?;
    s.skip_spaces();
    s.literal(b"target_cpu=")?;
    let cpu = s.u32()?;
    Some((pid, prio, cpu))
}

/// `sscanf(s, " pid=%u prio=%u success=%u target_cpu=%u", ...)`: returns the
/// PID, the priority and the CPU. The success value is read and dropped, as in
/// the C++.
fn scan_sched_wakeup_four(text: &[u8]) -> Option<(u32, u32, u32)> {
    let mut s = Scanner::new(text);
    s.skip_spaces();
    s.literal(b"pid=")?;
    let pid = s.u32()?;
    s.skip_spaces();
    s.literal(b"prio=")?;
    let prio = s.u32()?;
    s.skip_spaces();
    s.literal(b"success=")?;
    let _success = s.u32()?;
    s.skip_spaces();
    s.literal(b"target_cpu=")?;
    let cpu = s.u32()?;
    Some((pid, prio, cpu))
}

/// `sscanf(s, " next_pid=%d next_prio=%d", ...)`.
fn scan_sched_switch(text: &[u8]) -> Option<u32> {
    let mut s = Scanner::new(text);
    s.skip_spaces();
    s.literal(b"next_pid=")?;
    let next_pid = s.i32()?;
    s.skip_spaces();
    s.literal(b"next_prio=")?;
    let _next_prio = s.i32()?;
    Some(next_pid as u32)
}

/// `sscanf(s, "new_freq=%d", ...)`.
fn scan_gpu_freq(text: &[u8]) -> Option<i32> {
    let mut s = Scanner::new(text);
    s.literal(b"new_freq=")?;
    s.i32()
}

/// `SortByTimestampPred`: by timestamp, then the longer event first.
fn sort_by_timestamp(lhs: &ArcTracingEvent, rhs: &ArcTracingEvent) -> Ordering {
    match lhs.get_timestamp().cmp(&rhs.get_timestamp()) {
        Ordering::Equal => rhs.get_duration().cmp(&lhs.get_duration()),
        other => other,
    }
}

/// `BuildSelector(query)`: the segments of `query` separated by '/'. Each
/// segment is trimmed of ASCII whitespace, and empty segments are dropped.
fn build_selector(query: &str) -> Vec<ArcTracingEventMatcher> {
    query
        .split('/')
        .map(trim_ascii_whitespace)
        .filter(|segment| !segment.is_empty())
        .map(ArcTracingEventMatcher::from_data)
        .collect()
}

/// `SelectRecursively(level, event, selector, collector)`.
fn select_recursively<'a>(
    level: usize,
    event: &'a ArcTracingEvent,
    selector: &[ArcTracingEventMatcher],
    collector: &mut TracingEventPtrs<'a>,
) {
    let Some(matcher) = selector.get(level) else {
        return;
    };
    if !matcher.matches(event) {
        return;
    }
    if level + 1 == selector.len() {
        collector.push(event);
    } else {
        for child in event.children() {
            select_recursively(level + 1, child, selector, collector);
        }
    }
}

/// `HandleGraphicsEvent`: a `tracing_mark_write` event of the systrace.
fn handle_graphics_event(
    context: &mut GraphicsEventsContext,
    timestamp: u64,
    tid: u32,
    line: &[u8],
    event_position: usize,
) -> bool {
    if event_position + TRACE_EVENT_CLOCK_SYNC.len() < line.len()
        && starts_at(line, event_position, TRACE_EVENT_CLOCK_SYNC)
    {
        // Ignore this service message.
        return true;
    }
    if byte_at(line, event_position + 1) != b'|' {
        return false; // Cannot recognize trace marker event.
    }
    let phase = byte_at(line, event_position);
    match phase {
        TRACE_EVENT_PHASE_BEGIN | TRACE_EVENT_PHASE_COUNTER => {
            let Some((name_pos, pid)) = parse_uint32(line, event_position + 2, b'|') else {
                return false; // Cannot parse pid of trace event.
            };
            let name = bytes_to_string(line.get(name_pos + 1..).unwrap_or_default());
            let mut event = ArcTracingEvent::new(Dict::new());
            event.set_pid(pid as i32);
            event.set_tid(tid as i32);
            event.set_timestamp(timestamp);
            event.set_category(ANDROID_CATEGORY);
            event.set_name(&name);
            let index = context.converted_events.len();
            if phase == TRACE_EVENT_PHASE_BEGIN {
                context
                    .per_thread_pending_events_stack
                    .entry(tid)
                    .or_default()
                    .push(index);
            } else {
                event.set_phase(TRACE_EVENT_PHASE_COUNTER);
            }
            context.converted_events.push(event);
        }
        TRACE_EVENT_PHASE_END => {
            let stack = context
                .per_thread_pending_events_stack
                .entry(tid)
                .or_default();
            // The beginning event may not exist.
            if stack.is_empty() {
                return true;
            }
            if parse_uint32(line, event_position + 2, 0).is_none() {
                return false; // Cannot parse pid of trace event.
            }
            let Some(index) = stack.pop() else {
                return true;
            };
            if let Some(completed_event) = context.converted_events.get_mut(index) {
                completed_event.set_phase(TRACE_EVENT_PHASE_COMPLETE);
                completed_event
                    .set_duration(timestamp.wrapping_sub(completed_event.get_timestamp()));
            }
        }
        TRACE_EVENT_PHASE_ASYNC_BEGIN | TRACE_EVENT_PHASE_ASYNC_END => {
            let Some((name_pos, pid)) = parse_uint32(line, event_position + 2, b'|') else {
                return false; // Cannot parse pid of trace event.
            };
            let Some(id_pos) = find_byte(line, name_pos + 2, b'|') else {
                return false; // Cannot parse name|id of trace event.
            };
            let name = bytes_to_string(line.get(name_pos + 1..id_pos).unwrap_or_default());
            let id = bytes_to_string(line.get(id_pos + 1..).unwrap_or_default());
            let mut event = ArcTracingEvent::new(Dict::new());
            event.set_phase(phase);
            event.set_pid(pid as i32);
            event.set_tid(tid as i32);
            event.set_timestamp(timestamp);
            event.set_category(ANDROID_CATEGORY);
            event.set_name(&name);
            // The id is weak, and can be the same in other processes or for
            // other event names.
            let full_id = line.get(event_position + 2..).unwrap_or_default().to_vec();
            event.set_id(&id);
            let key = (phase, full_id);
            if context.pending_asynchronous_events.contains_key(&key) {
                // A duplicate, as the animator:opacity trace of Android can
                // give. Ignore it.
                return true;
            }
            context.pending_asynchronous_events.insert(key, event);
        }
        _ => return false, // Unsupported type of trace event.
    }
    true
}

/// `HandleCpuIdle`.
fn handle_cpu_idle(
    all_cpu_events: &mut AllCpuEvents,
    timestamp: u64,
    cpu_id: u32,
    tid: u32,
    line: &[u8],
    event_position: usize,
) -> bool {
    if tid != 0 {
        return false; // cpu_idle belongs to non-idle thread.
    }
    let text = line.get(event_position..).unwrap_or_default();
    let Some((state, cpu_id_from_event)) = scan_cpu_idle(text) else {
        return false;
    };
    if cpu_id != cpu_id_from_event {
        return false;
    }
    let event_type = if state == 0xffff_ffff {
        ArcCpuEventType::IdleOut
    } else {
        ArcCpuEventType::IdleIn
    };
    add_all_cpu_event(all_cpu_events, cpu_id, timestamp, event_type, 0)
}

/// `HandleSchedWakeUp`.
fn handle_sched_wakeup(
    all_cpu_events: &mut AllCpuEvents,
    formats: &mut SchedWakeUpFormats,
    timestamp: u64,
    line: &[u8],
    event_position: usize,
) -> bool {
    let text = line.get(event_position..).unwrap_or_default();
    let Some(offset) = find_subslice(text, b" pid=") else {
        return false; // Failed to parse sched_wakeup event.
    };
    let data = text.get(offset..).unwrap_or_default();

    // Try the formats in order. In case one does not match, it is not used in
    // the future.
    let mut parsed: Option<(u32, u32, u32)> = None;
    if formats.three_fields {
        parsed = scan_sched_wakeup_three(data);
        formats.three_fields = parsed.is_some();
    }
    if parsed.is_none() && formats.four_fields {
        parsed = scan_sched_wakeup_four(data);
        formats.four_fields = parsed.is_some();
    }
    let Some((target_tid, _target_priority, target_cpu_id)) = parsed else {
        return false; // Failed to parse sched_wakeup event.
    };
    if target_tid == 0 {
        return false; // Cannot wake-up idle thread.
    }
    add_all_cpu_event(
        all_cpu_events,
        target_cpu_id,
        timestamp,
        ArcCpuEventType::WakeUp,
        target_tid,
    )
}

/// `HandleSchedSwitch`.
fn handle_sched_switch(
    all_cpu_events: &mut AllCpuEvents,
    timestamp: u64,
    cpu_id: u32,
    line: &[u8],
    event_position: usize,
) -> bool {
    let text = line.get(event_position..).unwrap_or_default();
    let Some(offset) = find_subslice(text, b" next_pid=") else {
        return false; // Failed to parse sched_switch event.
    };
    let data = text.get(offset..).unwrap_or_default();
    let Some(next_tid) = scan_sched_switch(data) else {
        return false;
    };
    add_all_cpu_event(
        all_cpu_events,
        cpu_id,
        timestamp,
        ArcCpuEventType::Active,
        next_tid,
    )
}

/// `HandleGpuFreq`.
fn handle_gpu_freq(
    value_events: &mut ValueEvents,
    timestamp: u64,
    line: &[u8],
    event_position: usize,
) -> bool {
    let text = line.get(event_position..).unwrap_or_default();
    let Some(new_freq) = scan_gpu_freq(text) else {
        return false; // Failed to parse GPU freq event.
    };
    value_events.push(ArcValueEvent::new(
        timestamp as i64,
        ArcValueEventType::GpuFrequency,
        new_freq,
    ));
    true
}

/// Text of the trace as a `String`. Invalid UTF-8 is replaced.
fn bytes_to_string(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `ArcTracingModel`: the model built from the trace.
pub struct ArcTracingModel {
    /// The events per thread. The key is the pid and the tid together.
    per_thread_events: BTreeMap<u64, TracingEvents>,
    /// The events per asynchronous id.
    group_events: BTreeMap<String, TracingEvents>,
    nongroup_events: TracingEvents,
    system_model: ArcSystemModel,
    min_timestamp: u64,
    max_timestamp: u64,
    sched_wakeup_formats: SchedWakeUpFormats,
}

impl Default for ArcTracingModel {
    fn default() -> Self {
        Self::new()
    }
}

impl ArcTracingModel {
    /// `ArcTracingModel()`: an empty model that keeps all timestamps.
    pub fn new() -> Self {
        ArcTracingModel {
            per_thread_events: BTreeMap::new(),
            group_events: BTreeMap::new(),
            nongroup_events: Vec::new(),
            system_model: ArcSystemModel::new(),
            min_timestamp: 0,
            max_timestamp: u64::MAX,
            sched_wakeup_formats: SchedWakeUpFormats::default(),
        }
    }

    /// `SetMinMaxTime(min, max)`: events outside of `[min, max)` are dropped.
    ///
    /// # Panics
    ///
    /// Panics unless `min_timestamp < max_timestamp`, as `CHECK_LT` does.
    pub fn set_min_max_time(&mut self, min_timestamp: u64, max_timestamp: u64) {
        assert!(min_timestamp < max_timestamp);
        self.min_timestamp = min_timestamp;
        self.max_timestamp = max_timestamp;
    }

    /// `Build(data)`: builds the model from trace data in JSON. Returns false if
    /// the model cannot be built.
    pub fn build(&mut self, data: &str) -> bool {
        let Some(value) = Value::from_json_with(data, JsonOptions::CHROMIUM_EXTENSIONS) else {
            return false; // Cannot parse trace data.
        };
        let Value::Dict(mut dictionary) = value else {
            return false; // Trace data is not dictionary.
        };
        if let Some(sys_traces) = dictionary.get("systemTraceEvents").and_then(Value::as_str) {
            if !self.convert_sys_traces(sys_traces) {
                return false; // Failed to convert systrace data.
            }
        }
        let Some(Value::List(events)) = dictionary.remove("traceEvents") else {
            return false; // No trace events.
        };
        if !self.process_event(events) {
            return false; // Failed to process events.
        }
        for group in self.group_events.values_mut() {
            group.sort_by(sort_by_timestamp);
        }
        self.nongroup_events.sort_by(sort_by_timestamp);
        true
    }

    /// `GetRoots()`: the root events of the groups, then of the threads, then
    /// the events that are not in a group.
    pub fn get_roots(&self) -> TracingEventPtrs<'_> {
        let mut result: TracingEventPtrs<'_> = Vec::new();
        for events in self.group_events.values() {
            result.extend(events.iter());
        }
        for events in self.per_thread_events.values() {
            result.extend(events.iter());
        }
        result.extend(self.nongroup_events.iter());
        result
    }

    /// `Select(query)`: the events that `query` selects from each root.
    ///
    /// `query` is segments separated by '/', each in the format
    /// `category:name(arg_name=arg_value;..)`. See [`ArcTracingEventMatcher`].
    ///
    /// # Panics
    ///
    /// Panics if a segment is not a valid matcher, as the C++ `CHECK`s do.
    pub fn select(&self, query: &str) -> TracingEventPtrs<'_> {
        let mut collector = Vec::new();
        let selector = build_selector(query);
        for root in self.get_roots() {
            select_recursively(0, root, &selector, &mut collector);
        }
        collector
    }

    /// `Select(event, query)`: the events that `query` selects from the
    /// children of `event`.
    ///
    /// # Panics
    ///
    /// Panics if a segment is not a valid matcher, as the C++ `CHECK`s do.
    pub fn select_from<'a>(&self, event: &'a ArcTracingEvent, query: &str) -> TracingEventPtrs<'a> {
        let mut collector = Vec::new();
        let selector = build_selector(query);
        for child in event.children() {
            select_recursively(0, child, &selector, &mut collector);
        }
        collector
    }

    /// `GetGroupEvents(id)`: the events of the asynchronous group `id`.
    pub fn get_group_events(&self, id: &str) -> TracingEventPtrs<'_> {
        self.group_events
            .get(id)
            .map(|events| events.iter().collect())
            .unwrap_or_default()
    }

    /// `Dump(stream)`: writes the roots of the model.
    pub fn dump(&self, stream: &mut dyn fmt::Write) -> fmt::Result {
        for root in self.get_roots() {
            root.dump("", stream)?;
        }
        Ok(())
    }

    /// The system model.
    pub fn system_model(&self) -> &ArcSystemModel {
        &self.system_model
    }

    /// The system model.
    pub fn system_model_mut(&mut self) -> &mut ArcSystemModel {
        &mut self.system_model
    }

    /// `ProcessEvent(events)`: takes the events of the trace. Returns false if an
    /// event is not a dictionary, or is invalid.
    fn process_event(&mut self, events: List) -> bool {
        let mut parsed_events: TracingEvents = Vec::new();
        for event_data in events {
            let Value::Dict(dict) = event_data else {
                return false; // Event is not a dictionary.
            };
            let event = ArcTracingEvent::new(dict);
            let timestamp = event.get_timestamp();
            if timestamp < self.min_timestamp || timestamp >= self.max_timestamp {
                continue;
            }
            match event.get_phase() {
                TRACE_EVENT_PHASE_METADATA
                | TRACE_EVENT_PHASE_COMPLETE
                | TRACE_EVENT_PHASE_COUNTER
                | TRACE_EVENT_PHASE_ASYNC_BEGIN
                | TRACE_EVENT_PHASE_ASYNC_STEP_INTO
                | TRACE_EVENT_PHASE_ASYNC_END
                | TRACE_EVENT_PHASE_INSTANT => {}
                // Ignored: they are not used at the moment.
                _ => continue,
            }
            if !event.validate() {
                return false; // Invalid event found.
            }
            parsed_events.push(event);
        }

        // Events may come by closure, which means that an event that started
        // earlier can be a root for others that appear after their children.
        parsed_events.sort_by(sort_by_timestamp);

        for event in parsed_events {
            match event.get_phase() {
                TRACE_EVENT_PHASE_METADATA
                | TRACE_EVENT_PHASE_ASYNC_BEGIN
                | TRACE_EVENT_PHASE_ASYNC_STEP_INTO
                | TRACE_EVENT_PHASE_ASYNC_END => {}
                TRACE_EVENT_PHASE_INSTANT => self.nongroup_events.push(event),
                TRACE_EVENT_PHASE_COMPLETE | TRACE_EVENT_PHASE_COUNTER => {
                    let added = self.add_to_thread(event);
                    if !added {
                        return false; // Cannot add event to threads.
                    }
                }
                // The phases are filtered above.
                _ => {}
            }
        }
        true
    }

    /// `ConvertSysTraces(sys_traces)`: converts the text of the kernel trace.
    /// A line without a newline at its end is not read.
    fn convert_sys_traces(&mut self, sys_traces: &str) -> bool {
        let bytes = sys_traces.as_bytes();
        let mut new_line_pos: usize = 0;
        let mut context = GraphicsEventsContext::default();

        // The position of the '[' before the CPU#.
        let mut cpu_pos: usize = 0;
        let mut cpu_pos_found = false;

        // Each line ends at a newline.
        while let Some(end_line_pos) = find_byte(bytes, new_line_pos, b'\n') {
            let line = bytes.get(new_line_pos..end_line_pos).unwrap_or_default();
            new_line_pos = end_line_pos + 1;

            // Skip comments and empty lines.
            if line.is_empty() || line[0] == b'#' {
                continue;
            }

            // The space between TASK-PID and CPU# can vary between kernel
            // versions.
            if !cpu_pos_found {
                let Some(found) = find_byte(line, PID_POSITION + 1, b'[') else {
                    return false; // Cannot find CPU id in trace event.
                };
                cpu_pos = found;
                cpu_pos_found = true;
            }

            // CPU# is always in the form [###] (3 digits), followed by a space
            // and the start of the flags.
            let space_before_flags = cpu_pos + 5;
            if line.len() < cpu_pos + 12
                || byte_at(line, PID_POSITION) != b'-'
                || byte_at(line, cpu_pos.saturating_sub(1)) != b' '
                || byte_at(line, cpu_pos + 4) != b']'
                || byte_at(line, space_before_flags) != b' '
            {
                return false; // Cannot recognize trace event.
            }
            let space_after_flags = find_byte(line, space_before_flags + 1, b' ').unwrap_or(NPOS);
            // Expect at least 4 flags (kernel <= 5.10): five slots from the
            // preceding space to the following one.
            if space_after_flags.wrapping_sub(space_before_flags) < 5 {
                return false; // Fewer than 4 flags after CPU#.
            }

            let Some((_, tid)) = parse_uint32(line, PID_POSITION + 1, b' ') else {
                return false; // Cannot parse tid in trace event.
            };
            let tid_key = tid as i32;
            if !self.system_model.thread_map().contains_key(&tid_key) {
                let mut thread_name_start = 0;
                while byte_at(line, thread_name_start) == b' ' {
                    thread_name_start += 1;
                }
                let name_bytes = if thread_name_start <= PID_POSITION {
                    line.get(thread_name_start..PID_POSITION)
                } else {
                    line.get(thread_name_start..)
                };
                let name = bytes_to_string(name_bytes.unwrap_or_default());
                self.system_model
                    .thread_map_mut()
                    .insert(tid_key, ThreadInfo::new(ArcSystemModel::UNKNOWN_PID, &name));
            }

            let Some((_, cpu_id)) = parse_uint32(line, cpu_pos + 1, b']') else {
                return false; // Cannot parse CPU id in trace event.
            };

            let Some((pos_dot, timestamp_high)) =
                parse_uint32(line, space_after_flags.wrapping_add(1), b'.')
            else {
                return false; // Cannot parse timestamp in trace event.
            };
            let separator_position = parse_uint32(line, pos_dot + 1, b':');
            // Exactly six digits after the decimal point are expected, to match
            // the scale below.
            let Some((separator_position, timestamp_low)) = separator_position else {
                return false; // Cannot parse timestamp in trace event.
            };
            if separator_position != pos_dot + 7 {
                return false; // Cannot parse timestamp in trace event.
            }
            let timestamp = 1_000_000u64 * u64::from(timestamp_high) + u64::from(timestamp_low);
            if timestamp < self.min_timestamp || timestamp >= self.max_timestamp {
                continue;
            }

            let sep = separator_position;
            if starts_at(line, sep, TRACING_MARK_WRITE) {
                if !handle_graphics_event(
                    &mut context,
                    timestamp,
                    tid,
                    line,
                    sep + TRACING_MARK_WRITE.len(),
                ) {
                    return false;
                }
            } else if starts_at(line, sep, CPU_IDLE) {
                if !handle_cpu_idle(
                    self.system_model.all_cpu_events_mut(),
                    timestamp,
                    cpu_id,
                    tid,
                    line,
                    sep + CPU_IDLE.len(),
                ) {
                    return false;
                }
            } else if starts_at(line, sep, SCHED_WAKE_UP) {
                if !handle_sched_wakeup(
                    self.system_model.all_cpu_events_mut(),
                    &mut self.sched_wakeup_formats,
                    timestamp,
                    line,
                    sep + SCHED_WAKE_UP.len(),
                ) {
                    return false;
                }
            } else if starts_at(line, sep, SCHED_SWITCH) {
                if !handle_sched_switch(
                    self.system_model.all_cpu_events_mut(),
                    timestamp,
                    cpu_id,
                    line,
                    sep + SCHED_SWITCH.len(),
                ) {
                    return false;
                }
            } else if starts_at(line, sep, INTEL_GPU_FREQ_CHANGE) {
                if !handle_gpu_freq(
                    self.system_model.memory_events_mut(),
                    timestamp,
                    line,
                    sep + INTEL_GPU_FREQ_CHANGE.len(),
                ) {
                    return false;
                }
            } else if starts_at(line, sep, MSM_GPU_FREQ_CHANGE) {
                // msm_gpu_freq_change has the same format as
                // intel_gpu_freq_change.
                if !handle_gpu_freq(
                    self.system_model.memory_events_mut(),
                    timestamp,
                    line,
                    sep + MSM_GPU_FREQ_CHANGE.len(),
                ) {
                    return false;
                }
            }
        }

        // The asynchronous events go to their groups, in the order of their
        // keys.
        for (_, event) in std::mem::take(&mut context.pending_asynchronous_events) {
            let id = event.get_id();
            self.group_events.entry(id).or_default().push(event);
        }

        // Close all pending events, assuming that the last event has a zero
        // duration.
        for stack in context.per_thread_pending_events_stack.values() {
            let Some(&last_index) = stack.last() else {
                continue;
            };
            let last_timestamp = context
                .converted_events
                .get(last_index)
                .map_or(0, ArcTracingEvent::get_timestamp);
            for &index in stack {
                if let Some(pending_event) = context.converted_events.get_mut(index) {
                    let duration = last_timestamp.saturating_sub(pending_event.get_timestamp());
                    pending_event.set_duration(duration);
                    pending_event.set_phase(TRACE_EVENT_PHASE_COMPLETE);
                }
            }
        }

        // Put the events into the thread models.
        for converted_event in std::mem::take(&mut context.converted_events) {
            if !self.add_to_thread(converted_event) {
                return false; // Cannot add systrace event to threads.
            }
        }
        true
    }

    /// `AddToThread(event)`: adds the event as a new root of its thread, or as a
    /// child of the last root that contains it.
    fn add_to_thread(&mut self, event: ArcTracingEvent) -> bool {
        let full_id = (i64::from(event.get_pid()))
            .wrapping_mul(0x1_0000_0000)
            .wrapping_add(i64::from(event.get_tid())) as u64;
        let thread_roots = self.per_thread_events.entry(full_id).or_default();
        let is_new_root = match thread_roots.last() {
            None => true,
            Some(last) => last.classify_position_of(&event) == Position::After,
        };
        if is_new_root {
            // The first event of the thread, or an event after the last root.
            thread_roots.push(event);
            return true;
        }
        match thread_roots.last_mut() {
            Some(last) => last.append_child(event),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s1::arc_cpu_event::ArcCpuEvent;

    const TEST_EVENT: &str = r#"{"pid":4640,"tid":4641,"id":"1234","ts":14241877057,"ph":"X","cat":"exo",
        "name":"Surface::Attach",
        "args":{"buffer_id":"0x7f9f5110690","app_id":"org.chromium.arc.6"},
        "dur":10,"tdur":9,"tts":1216670360}"#;
    const TEST_EVENT2: &str = r#"{"args":{},"cat":"exo","id2":{"local":"0x2df1a3130a10"},
        "name":"BufferInUse","ph":"F","pid":17518,"tid":17518,
        "ts":7654346859.0,"tts":93686437}"#;

    /// Reads a trace event from JSON, as `JSONReader::Read` does in the C++
    /// tests.
    fn event_from_json(text: &str) -> ArcTracingEvent {
        let Some(Value::Dict(dict)) = Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS)
        else {
            panic!("the test event is a dictionary");
        };
        ArcTracingEvent::new(dict)
    }

    /// Builds a model from a trace whose systrace is `systrace`.
    fn build_systrace(systrace: &str) -> Option<ArcTracingModel> {
        let data = format!("{{\"traceEvents\":[],\"systemTraceEvents\":\"{systrace}\"}}");
        let mut model = ArcTracingModel::new();
        model.build(&data).then_some(model)
    }

    #[test]
    fn system_trace_event_timestamp_parsing() {
        {
            let model = build_systrace(
                "  surfaceflinger-9772  [000] ...0 80156.539255: tracing_mark_write: B|15|acquireBuffer\\n",
            )
            .expect("valid trace");
            let events = model.select("android:acquireBuffer");
            assert_eq!(1, events.len());
            assert_eq!(15, events[0].get_pid());
            assert_eq!("android", events[0].get_category());
            assert_eq!("acquireBuffer", events[0].get_name());
            assert_eq!(b'X', events[0].get_phase());
            assert_eq!(80_156_539_255, events[0].get_timestamp());
            assert_eq!(0, events[0].get_duration());
        }
        // Six digits are needed after the decimal point.
        assert!(build_systrace(
            "  surfaceflinger-9772  [000] ...0 999.12345: tracing_mark_write: B|15|acquireBuffer\\n"
        )
        .is_none());
        assert!(build_systrace(
            "  surfaceflinger-9772  [000] ...0 999.1234567: tracing_mark_write: B|15|acquireBuffer\\n"
        )
        .is_none());
    }

    /// Builds a model with the flags `flag_field` in the systrace line, and
    /// checks the event. Returns false if the model cannot be built.
    fn test_system_trace_event_extra_flags(flag_field: &str) -> bool {
        let systrace = format!(
            "  surfaceflinger-9772  [000] {flag_field} 987.123456: tracing_mark_write: B|51|acquireBuffer\\n"
        );
        let Some(model) = build_systrace(&systrace) else {
            return false;
        };
        let events = model.select("android:acquireBuffer");
        assert_eq!(1, events.len());
        assert_eq!(51, events[0].get_pid());
        assert_eq!("android", events[0].get_category());
        assert_eq!("acquireBuffer", events[0].get_name());
        assert_eq!(b'X', events[0].get_phase());
        assert_eq!(987_123_456, events[0].get_timestamp());
        assert_eq!(0, events[0].get_duration());
        true
    }

    #[test]
    fn system_trace_event_more_flags() {
        assert!(!test_system_trace_event_extra_flags(""));
        assert!(!test_system_trace_event_extra_flags("0"));
        assert!(!test_system_trace_event_extra_flags(".0"));
        assert!(!test_system_trace_event_extra_flags("..0"));
        assert!(test_system_trace_event_extra_flags("...0"));
        assert!(test_system_trace_event_extra_flags("....0"));
        assert!(test_system_trace_event_extra_flags(".....0"));
        assert!(test_system_trace_event_extra_flags("......0"));
    }

    #[test]
    fn system_trace_event_cpu_event_processing() {
        let systrace = concat!(
            "          <idle>-0     [000] d..0 123.000001: cpu_idle: state=0 cpu_id=0\\n",
            "          <idle>-0     [000] dn.0 123.000002: cpu_idle: state=4294967295 cpu_id=0\\n",
            "          <idle>-0     [000] dnh3 123.000003: sched_wakeup: comm=foo pid=15821 prio=115 target_cpu=000\\n",
            "          <idle>-0     [000] d..3 123.000004: sched_switch: prev_comm=bar prev_pid=0 prev_prio=120 prev_state=R ==> next_comm=baz next_pid=15821 next_prio=115\\n",
        );
        let model = build_systrace(systrace).expect("valid trace");
        let cpu_events = model.system_model().all_cpu_events();
        assert_eq!(1, cpu_events.len());
        let cpu0_events: &[ArcCpuEvent] = &cpu_events[0];
        assert_eq!(4, cpu0_events.len());
        assert_eq!(123_000_001, cpu0_events[0].timestamp);
        assert_eq!(ArcCpuEventType::IdleIn, cpu0_events[0].r#type);
        assert_eq!(0, cpu0_events[0].tid);
        assert_eq!(123_000_002, cpu0_events[1].timestamp);
        assert_eq!(ArcCpuEventType::IdleOut, cpu0_events[1].r#type);
        assert_eq!(0, cpu0_events[1].tid);
        assert_eq!(123_000_003, cpu0_events[2].timestamp);
        assert_eq!(ArcCpuEventType::WakeUp, cpu0_events[2].r#type);
        assert_eq!(15821, cpu0_events[2].tid);
        assert_eq!(123_000_004, cpu0_events[3].timestamp);
        assert_eq!(ArcCpuEventType::Active, cpu0_events[3].r#type);
        assert_eq!(15821, cpu0_events[3].tid);
    }

    #[test]
    fn event() {
        let event = event_from_json(TEST_EVENT);
        assert_eq!(4640, event.get_pid());
        assert_eq!(4641, event.get_tid());
        assert_eq!("1234", event.get_id());
        assert_eq!("exo", event.get_category());
        assert_eq!("Surface::Attach", event.get_name());
        assert_eq!(b'X', event.get_phase());
        assert_eq!(14_241_877_057, event.get_timestamp());
        assert_eq!(10, event.get_duration());
        assert_eq!(14_241_877_067, event.get_end_timestamp());
        assert_eq!("0x7f9f5110690", event.get_arg_as_string("buffer_id", ""));
        assert_eq!("default", event.get_arg_as_string("_buffer_id", "default"));
    }

    #[test]
    fn event_id2() {
        let event = event_from_json(TEST_EVENT2);
        assert_eq!(17518, event.get_pid());
        assert_eq!(17518, event.get_tid());
        assert_eq!("0x2df1a3130a10", event.get_id());
        assert_eq!("exo", event.get_category());
        assert_eq!("BufferInUse", event.get_name());
        assert_eq!(b'F', event.get_phase());
        assert_eq!(7_654_346_859, event.get_timestamp());
        assert_eq!(0, event.get_duration());
        assert_eq!(7_654_346_859, event.get_end_timestamp());
    }

    #[test]
    fn event_classification() {
        let event = event_from_json(TEST_EVENT);
        let mut event_before = event_from_json(TEST_EVENT);
        event_before.set_timestamp(event.get_timestamp() - event.get_duration());
        assert_eq!(Position::Before, event.classify_position_of(&event_before));

        let mut event_after = event_from_json(TEST_EVENT);
        event_after.set_timestamp(event.get_timestamp() + event.get_duration());
        assert_eq!(Position::After, event.classify_position_of(&event_after));

        let mut event_inside = event_from_json(TEST_EVENT);
        event_inside.set_timestamp(event.get_timestamp() + 1);
        event_inside.set_duration(event.get_duration() - 2);
        assert_eq!(Position::Inside, event.classify_position_of(&event_inside));
        assert_eq!(Position::Inside, event.classify_position_of(&event));

        let mut event_overlap = event_from_json(TEST_EVENT);
        event_overlap.set_timestamp(event.get_timestamp() + 1);
        assert_eq!(
            Position::Overlap,
            event.classify_position_of(&event_overlap)
        );
        event_overlap.set_timestamp(event.get_timestamp());
        event_overlap.set_duration(event.get_duration() + 1);
        assert_eq!(
            Position::Overlap,
            event.classify_position_of(&event_overlap)
        );
        event_overlap.set_timestamp(event.get_timestamp() - 1);
        event_overlap.set_duration(event.get_duration() + 2);
        assert_eq!(
            Position::Overlap,
            event.classify_position_of(&event_overlap)
        );
    }

    #[test]
    fn event_append_child() {
        let mut event = event_from_json(TEST_EVENT);
        let mut event_overlap = event_from_json(TEST_EVENT);
        event_overlap.set_timestamp(event.get_timestamp() + 1);
        assert!(!event.append_child(event_overlap));

        let mut event1 = event_from_json(TEST_EVENT);
        event1.set_timestamp(event.get_timestamp() + 4);
        event1.set_duration(2);
        assert!(event.append_child(event1));
        assert_eq!(1, event.children().len());

        let mut event2 = event_from_json(TEST_EVENT);
        event2.set_timestamp(event.get_timestamp());
        event2.set_duration(2);
        assert!(!event.append_child(event2));
        assert_eq!(1, event.children().len());

        let mut event3 = event_from_json(TEST_EVENT);
        event3.set_timestamp(event.get_timestamp() + 5);
        event3.set_duration(1);
        assert!(event.append_child(event3));
        assert_eq!(1, event.children().len());
        assert_eq!(1, event.children()[0].children().len());

        let mut event4 = event_from_json(TEST_EVENT);
        event4.set_timestamp(event.get_timestamp() + 6);
        event4.set_duration(2);
        assert!(event.append_child(event4));
        assert_eq!(2, event.children().len());
    }

    #[test]
    fn event_matcher() {
        let event = event_from_json(TEST_EVENT);
        assert!(ArcTracingEventMatcher::new().matches(&event));
        assert!(ArcTracingEventMatcher::new()
            .set_phase(b'X')
            .matches(&event));
        assert!(!ArcTracingEventMatcher::new()
            .set_phase(b'P')
            .matches(&event));
        assert!(ArcTracingEventMatcher::new()
            .set_category("exo")
            .matches(&event));
        assert!(!ArcTracingEventMatcher::new()
            .set_category("_exo")
            .matches(&event));
        assert!(ArcTracingEventMatcher::new()
            .set_name("Surface::Attach")
            .matches(&event));
        assert!(!ArcTracingEventMatcher::new()
            .set_name("_Surface::Attach")
            .matches(&event));
        assert!(ArcTracingEventMatcher::new()
            .add_argument("buffer_id", "0x7f9f5110690")
            .matches(&event));
        assert!(ArcTracingEventMatcher::new()
            .add_argument("buffer_id", "0x7f9f5110690")
            .add_argument("app_id", "org.chromium.arc.6")
            .matches(&event));
        assert!(!ArcTracingEventMatcher::new()
            .add_argument("_buffer_id", "0x7f9f5110690")
            .matches(&event));
        assert!(!ArcTracingEventMatcher::new()
            .add_argument("buffer_id", "_0x7f9f5110690")
            .matches(&event));
        assert!(
            ArcTracingEventMatcher::from_data("exo:Surface::Attach(buffer_id=0x7f9f5110690)")
                .matches(&event)
        );
        assert!(!ArcTracingEventMatcher::from_data(
            "_exo:_Surface::Attach(buffer_id=_0x7f9f5110690)"
        )
        .matches(&event));
    }
}
