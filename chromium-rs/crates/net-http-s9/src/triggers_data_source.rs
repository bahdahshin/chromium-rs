// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/background_tracing/triggers_data_source.{h,cc}`.
//!
//! `TriggersDataSource` writes a `chrome_trigger` packet into the trace when a
//! background tracing rule triggers. The perfetto data source is not ported. The
//! trace session is the caller's [`TriggerTraceSink`]: `emit_trigger` writes only
//! when a sink is given, which is when the C++ `Trace()` would run its lambda.

use chromium_base::time::TimeTicks;

use crate::background_tracing_rule::BackgroundTracingRule;

/// `kTraceClockId` on Linux, which is `BUILTIN_CLOCK_MONOTONIC` in perfetto's
/// `BuiltinClock` enum. Mac and Windows use `BUILTIN_CLOCK_BOOTTIME` (6) there,
/// which is not ported.
pub const TRACE_CLOCK_ID: u32 = 3;

/// The name of the data source, `org.chromium.triggers`.
pub const DATA_SOURCE_NAME: &str = "org.chromium.triggers";

/// The fields of the `chrome_trigger` packet that `emit_trigger` writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChromeTriggerPacket {
    /// The trigger time, in nanoseconds on the trace clock.
    pub timestamp_ns: i64,
    pub timestamp_clock_id: u32,
    pub trigger_name: String,
    pub trigger_name_hash: u32,
    pub flow_id: u64,
}

/// The trace session that receives trigger packets.
pub trait TriggerTraceSink {
    /// `TRACE_TIME_TICKS_NOW()`, the trace clock now.
    fn now(&self) -> TimeTicks;

    /// Writes one packet.
    fn write_trigger(&self, packet: ChromeTriggerPacket);
}

/// The triggers data source. It has no state, since the trace session is passed
/// in.
#[derive(Clone, Copy, Debug, Default)]
pub struct TriggersDataSource;

impl TriggersDataSource {
    /// Registers the data source with the tracing service, using `register`.
    ///
    /// # Panics
    ///
    /// Panics if `register` returns false, as the C++ `CHECK` does.
    pub fn register(register: impl FnOnce(&str) -> bool) {
        assert!(
            register(DATA_SOURCE_NAME),
            "the triggers data source must register"
        );
    }

    /// Writes a trigger packet for `triggered_rule`, when `sink` is given. The
    /// timestamp is `timestamp`, or the sink's trace clock now.
    pub fn emit_trigger(
        sink: Option<&dyn TriggerTraceSink>,
        triggered_rule: &BackgroundTracingRule,
        timestamp: Option<TimeTicks>,
    ) {
        let Some(sink) = sink else {
            return;
        };
        let trigger_time = timestamp.unwrap_or_else(|| sink.now());
        let timestamp_ns = trigger_time.since_origin().in_micros().saturating_mul(1000);
        sink.write_trigger(ChromeTriggerPacket {
            timestamp_ns,
            timestamp_clock_id: TRACE_CLOCK_ID,
            trigger_name: triggered_rule.rule_name().to_string(),
            trigger_name_hash: triggered_rule.field_trial_name_hash(),
            flow_id: triggered_rule.flow_id(),
        });
    }

    /// The data source starts with no per-session state, so this does nothing.
    /// `StartArgs` of perfetto is not ported.
    pub fn on_start(&self) {}

    /// The data source stops with no per-session state, so this does nothing.
    /// `StopArgs` of perfetto is not ported.
    pub fn on_stop(&self) {}
}
