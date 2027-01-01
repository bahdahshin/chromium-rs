// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/common/frame_sinks/begin_frame_args.{h,cc}`.

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::value::{Dict, Value};

/// `BeginFrameArgs::BeginFrameArgsType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BeginFrameArgsType {
    #[default]
    Invalid,
    Normal,
    Missed,
}

impl BeginFrameArgsType {
    /// `BeginFrameArgs::TypeToString`.
    pub fn type_to_string(self) -> &'static str {
        match self {
            Self::Invalid => "INVALID",
            Self::Normal => "NORMAL",
            Self::Missed => "MISSED",
        }
    }
}

/// `base::TimeDelta * double`, truncated towards zero and saturated.
fn mul_f64(delta: TimeDelta, factor: f64) -> TimeDelta {
    TimeDelta::from_micros((delta.in_micros() as f64 * factor) as i64)
}

/// `TimeDelta::InMicrosecondsF()`.
fn in_micros_f64(delta: TimeDelta) -> f64 {
    if delta == TimeDelta::MIN {
        f64::NEG_INFINITY
    } else if delta == TimeDelta::MAX {
        f64::INFINITY
    } else {
        delta.in_micros() as f64
    }
}

/// `TimeTicks::since_origin().InMicrosecondsF()`.
fn ticks_micros_f64(ticks: TimeTicks) -> f64 {
    in_micros_f64(ticks.since_origin())
}

/// `BeginFrameId`: identifies a BeginFrame by its source and sequence number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BeginFrameId {
    pub source_id: u64,
    pub sequence_number: u64,
}

impl BeginFrameId {
    pub fn new(source_id: u64, sequence_number: u64) -> Self {
        Self {
            source_id,
            sequence_number,
        }
    }

    /// `IsNextInSequenceTo`.
    pub fn is_next_in_sequence_to(&self, previous: &BeginFrameId) -> bool {
        self.source_id == previous.source_id && self.sequence_number > previous.sequence_number
    }

    /// `IsSequenceValid`.
    pub fn is_sequence_valid(&self) -> bool {
        BeginFrameArgs::K_INVALID_FRAME_NUMBER != self.sequence_number
    }

    /// `ToString`: a JSON object. The keys come out in sorted order.
    pub fn to_string_json(&self) -> String {
        let mut dict = Dict::new();
        dict.insert("source_id".into(), Value::Int(self.source_id as i32));
        dict.insert(
            "sequence_number".into(),
            Value::Int(self.sequence_number as i32),
        );
        Value::Dict(dict).to_json()
    }
}

/// `PossibleDeadline`: one deadline the OS may pick for a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PossibleDeadline {
    /// Passed during swap to select the deadline.
    pub vsync_id: i64,
    /// Time delta from `BeginFrameArgs::frame_time` when the receiving
    /// pipeline stage starts to do its work.
    pub latch_delta: TimeDelta,
    /// Time delta from `BeginFrameArgs::frame_time` when the frame is expected
    /// to be presented to the user.
    pub present_delta: TimeDelta,
}

impl PossibleDeadline {
    pub fn new(vsync_id: i64, latch_delta: TimeDelta, present_delta: TimeDelta) -> Self {
        Self {
            vsync_id,
            latch_delta,
            present_delta,
        }
    }

    /// `SetTraceTimelineData`: writes the fields into a frame timeline of the
    /// trace, in microseconds.
    pub fn set_trace_timeline_data(&self, timeline: &mut dyn FrameTimelineWriter) {
        timeline.set_vsync_id(self.vsync_id);
        timeline.set_latch_delta_us(self.latch_delta.in_micros());
        timeline.set_present_delta_us(self.present_delta.in_micros());
    }
}

/// `perfetto::protos::pbzero::BeginFrameArgsV2::BeginFrameArgsType`. Only the
/// names are kept here: the numbers belong to the protocol buffer, which the
/// trace writer supplies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeginFrameArgsV2Type {
    Invalid,
    Normal,
    Missed,
}

/// The setters of `perfetto::protos::pbzero::BeginFrameArgsV2` that
/// `AsProtozeroInto` calls. Perfetto is in no crate, so the trace writer
/// implements this trait.
pub trait BeginFrameArgsV2Writer {
    fn set_type(&mut self, value: BeginFrameArgsV2Type);
    fn set_source_id(&mut self, value: u64);
    fn set_sequence_number(&mut self, value: u64);
    fn set_frames_throttled_since_last(&mut self, value: u64);
    fn set_frame_time_us(&mut self, value: i64);
    fn set_deadline_us(&mut self, value: i64);
    fn set_interval_delta_us(&mut self, value: i64);
    fn set_unthrottled_interval_delta_us(&mut self, value: i64);
    fn set_on_critical_path(&mut self, value: bool);
    fn set_animate_only(&mut self, value: bool);
    /// `set_source_location_iid`. Only written in debug builds.
    #[cfg(debug_assertions)]
    fn set_source_location_iid(&mut self, value: u64);
}

/// The part of `perfetto::EventContext` that `AsProtozeroInto` uses.
pub trait EventContextInterner {
    /// `base::trace_event::InternedSourceLocation::Get(&ctx, location)`: the
    /// interned id of a source location.
    fn intern_source_location(&mut self, location: &str) -> u64;
}

/// `perfetto::protos::pbzero::AndroidChoreographerFrameCallbackData_FrameTimeline`,
/// the setters that `SetTraceTimelineData` calls.
pub trait FrameTimelineWriter {
    fn set_vsync_id(&mut self, value: i64);
    fn set_latch_delta_us(&mut self, value: i64);
    fn set_present_delta_us(&mut self, value: i64);
}

/// `TypeToProtozeroEnum`.
fn type_to_protozero_enum(type_: BeginFrameArgsType) -> BeginFrameArgsV2Type {
    match type_ {
        BeginFrameArgsType::Invalid => BeginFrameArgsV2Type::Invalid,
        BeginFrameArgsType::Normal => BeginFrameArgsV2Type::Normal,
        BeginFrameArgsType::Missed => BeginFrameArgsV2Type::Missed,
    }
}

/// `PossibleDeadlines`: the deadlines of a frame, and the index of the one the
/// OS prefers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PossibleDeadlines {
    /// Index into `deadlines` picked by the OS as the default.
    os_preferred_index: usize,
    deadlines: Vec<PossibleDeadline>,
}

impl PossibleDeadlines {
    /// # Panics
    ///
    /// Panics unless `os_preferred_index` is smaller than the number of
    /// deadlines (`CHECK_LT`).
    pub fn new(os_preferred_index: usize, deadlines: Vec<PossibleDeadline>) -> Self {
        assert!(os_preferred_index < deadlines.len());
        Self {
            os_preferred_index,
            deadlines,
        }
    }

    pub fn empty(&self) -> bool {
        self.deadlines.is_empty()
    }

    pub fn size(&self) -> usize {
        self.deadlines.len()
    }

    /// `GetOSPreferredDeadline`. An empty list gives `None`.
    pub fn get_os_preferred_deadline(&self) -> Option<&PossibleDeadline> {
        self.deadlines.get(self.os_preferred_index)
    }

    /// `GetDeadlineByIndex`. An index past the end gives `None`.
    pub fn get_deadline_by_index(&self, index: usize) -> Option<&PossibleDeadline> {
        self.deadlines.get(index)
    }

    pub fn os_preferred_index(&self) -> usize {
        self.os_preferred_index
    }

    pub fn deadlines(&self) -> &[PossibleDeadline] {
        &self.deadlines
    }
}

/// `BeginFrameArgs`: the arguments of one BeginFrame.
///
/// The C++ `created_from` location is kept in every build as a plain string.
/// `Create` takes it as the first argument, and the empty string means that
/// no location was given.
#[derive(Clone, Debug, PartialEq)]
pub struct BeginFrameArgs {
    /// The time at which the frame started.
    pub frame_time: TimeTicks,
    /// The time by which the receiving pipeline stage should do its work.
    pub deadline: TimeTicks,
    /// The inverse of the desired frame rate.
    pub interval: TimeDelta,
    /// The inverse of the maximum possible hardware refresh rate. If positive,
    /// this is the minimum possible vsync interval.
    pub unthrottled_interval: TimeDelta,
    pub frame_id: BeginFrameId,
    /// The id used for trace events. -1 when not set.
    pub trace_id: i64,
    /// The time when viz dispatched this to a client.
    pub dispatch_time: TimeTicks,
    /// For clients to denote when they received this being dispatched.
    pub client_arrival_time: TimeTicks,
    pub r#type: BeginFrameArgsType,
    pub on_critical_path: bool,
    /// If true, observers should only run the side effects of the BeginFrame
    /// and not produce a new CompositorFrame.
    pub animate_only: bool,
    /// Number of frames being skipped during throttling since the last
    /// BeginFrame sent.
    pub frames_throttled_since_last: u64,
    /// Not serialized for mojo. Internal to viz.
    pub possible_deadlines: PossibleDeadlines,
    /// Factor by which AChoreographer VSync callbacks were subsampled (1 when
    /// not subsampled).
    pub vsync_subsampling_factor: i32,
    /// VSync interval derived from `possible_deadlines`.
    pub deadline_derived_interval: Option<TimeDelta>,
    /// Where the BeginFrame was created. Empty when not given.
    pub created_from: &'static str,
}

impl BeginFrameArgs {
    /// `kStartingSourceId`.
    pub const K_STARTING_SOURCE_ID: u64 = 0;
    /// `kManualSourceId`: `source_id` of BeginFrameArgs not created by a
    /// BeginFrameSource.
    pub const K_MANUAL_SOURCE_ID: u64 = u32::MAX as u64;
    /// `kInvalidFrameNumber`.
    pub const K_INVALID_FRAME_NUMBER: u64 = 0;
    /// `kStartingFrameNumber`.
    pub const K_STARTING_FRAME_NUMBER: u64 = 1;
    /// `kUnthrottledIntervalJitterMultiplier` (a C++ float, exact in f64).
    pub const K_UNTHROTTLED_INTERVAL_JITTER_MULTIPLIER: f64 = 1.5;
    /// `kDefaultEstimatedDisplayDrawTimeRatio`: `1.f / 3`, as a float.
    pub const K_DEFAULT_ESTIMATED_DISPLAY_DRAW_TIME_RATIO: f32 = 1.0 / 3.0;

    /// `BeginFrameArgs()`: creates an invalid set of values.
    pub fn new() -> Self {
        Self {
            frame_time: TimeTicks::from_origin(TimeDelta::MIN),
            deadline: TimeTicks::from_origin(TimeDelta::MIN),
            interval: TimeDelta::from_micros(-1),
            unthrottled_interval: TimeDelta::from_micros(-1),
            frame_id: BeginFrameId::new(0, Self::K_INVALID_FRAME_NUMBER),
            trace_id: -1,
            dispatch_time: TimeTicks::default(),
            client_arrival_time: TimeTicks::default(),
            r#type: BeginFrameArgsType::Invalid,
            on_critical_path: true,
            animate_only: false,
            frames_throttled_since_last: 0,
            possible_deadlines: PossibleDeadlines::default(),
            vsync_subsampling_factor: 1,
            deadline_derived_interval: None,
            created_from: "",
        }
    }

    /// `BeginFrameArgs::Create`.
    ///
    /// # Panics
    ///
    /// Debug builds panic when `type` is `Invalid`, or when the frame
    /// number or the unthrottled interval are out of range (`DCHECK`).
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        location: &'static str,
        source_id: u64,
        sequence_number: u64,
        frame_time: TimeTicks,
        deadline: TimeTicks,
        interval: TimeDelta,
        r#type: BeginFrameArgsType,
        unthrottled_interval: TimeDelta,
    ) -> Self {
        debug_assert_ne!(r#type, BeginFrameArgsType::Invalid);
        let mut args = Self::with_fields(
            source_id,
            sequence_number,
            frame_time,
            deadline,
            interval,
            r#type,
            unthrottled_interval,
        );
        args.created_from = location;
        args
    }

    /// The private constructor of `BeginFrameArgs`.
    fn with_fields(
        source_id: u64,
        sequence_number: u64,
        frame_time: TimeTicks,
        deadline: TimeTicks,
        interval: TimeDelta,
        r#type: BeginFrameArgsType,
        unthrottled_interval: TimeDelta,
    ) -> Self {
        debug_assert!(Self::K_STARTING_FRAME_NUMBER <= sequence_number);
        let unthrottled_interval = if unthrottled_interval > TimeDelta::ZERO {
            unthrottled_interval
        } else {
            interval
        };
        if r#type != BeginFrameArgsType::Invalid && interval > TimeDelta::ZERO {
            debug_assert!(
                unthrottled_interval
                    <= mul_f64(interval, Self::K_UNTHROTTLED_INTERVAL_JITTER_MULTIPLIER)
            );
        }
        Self {
            frame_time,
            deadline,
            interval,
            unthrottled_interval,
            frame_id: BeginFrameId::new(source_id, sequence_number),
            r#type,
            ..Self::new()
        }
    }

    /// `DefaultInterval()`: 1/60 of a second.
    pub const fn default_interval() -> TimeDelta {
        TimeDelta::from_micros(1_000_000 / 60)
    }

    /// `MinInterval()`: the preferred interval when the producer can animate
    /// at the max interval supported by the Display.
    pub const fn min_interval() -> TimeDelta {
        TimeDelta::ZERO
    }

    /// `DefaultEstimatedDisplayDrawTime(interval)`.
    pub fn default_estimated_display_draw_time(interval: TimeDelta) -> TimeDelta {
        mul_f64(
            interval,
            Self::K_DEFAULT_ESTIMATED_DISPLAY_DRAW_TIME_RATIO as f64,
        )
    }

    /// `IsValid()`.
    pub fn is_valid(&self) -> bool {
        self.interval >= TimeDelta::ZERO
    }

    /// `AsValueInto`: writes the fields as trace values.
    pub fn as_value_into(&self, dict: &mut Dict) {
        dict.insert("type".into(), Value::String("BeginFrameArgs".into()));
        dict.insert(
            "subtype".into(),
            Value::String(self.r#type.type_to_string().into()),
        );
        dict.insert(
            "source_id".into(),
            Value::Int(self.frame_id.source_id as i32),
        );
        dict.insert(
            "sequence_number".into(),
            Value::Int(self.frame_id.sequence_number as i32),
        );
        dict.insert(
            "frames_throttled_since_last".into(),
            Value::Int(self.frames_throttled_since_last as i32),
        );
        dict.insert(
            "frame_time_us".into(),
            Value::Double(ticks_micros_f64(self.frame_time)),
        );
        dict.insert(
            "deadline_us".into(),
            Value::Double(ticks_micros_f64(self.deadline)),
        );
        dict.insert(
            "interval_us".into(),
            Value::Double(in_micros_f64(self.interval)),
        );
        dict.insert(
            "unthrottled_interval_us".into(),
            Value::Double(in_micros_f64(self.unthrottled_interval)),
        );
        #[cfg(debug_assertions)]
        dict.insert(
            "created_from".into(),
            Value::String(self.created_from.into()),
        );
        dict.insert(
            "on_critical_path".into(),
            Value::Bool(self.on_critical_path),
        );
        dict.insert("animate_only".into(), Value::Bool(self.animate_only));
        dict.insert(
            "has_possible_deadlines".into(),
            Value::Bool(!self.possible_deadlines.empty()),
        );
    }

    /// `ToString()`: the trace values as a JSON object, with sorted keys.
    pub fn to_string_json(&self) -> String {
        let mut dict = Dict::new();
        self.as_value_into(&mut dict);
        Value::Dict(dict).to_json()
    }

    /// `AsValue()`: the trace values, as a dictionary. The C++ returns a
    /// `ConvertableToTraceFormat` that holds the same values.
    pub fn as_value(&self) -> Dict {
        let mut dict = Dict::new();
        self.as_value_into(&mut dict);
        dict
    }

    /// `AsProtozeroInto`: writes the fields into the trace protocol buffer.
    pub fn as_protozero_into(
        &self,
        ctx: &mut dyn EventContextInterner,
        state: &mut dyn BeginFrameArgsV2Writer,
    ) {
        state.set_type(type_to_protozero_enum(self.r#type));
        state.set_source_id(self.frame_id.source_id);
        state.set_sequence_number(self.frame_id.sequence_number);
        state.set_frames_throttled_since_last(self.frames_throttled_since_last);
        state.set_frame_time_us(ticks_micros(self.frame_time));
        state.set_deadline_us(ticks_micros(self.deadline));
        state.set_interval_delta_us(self.interval.in_micros());
        state.set_unthrottled_interval_delta_us(self.unthrottled_interval.in_micros());
        state.set_on_critical_path(self.on_critical_path);
        state.set_animate_only(self.animate_only);
        #[cfg(debug_assertions)]
        state.set_source_location_iid(ctx.intern_source_location(self.created_from));
        #[cfg(not(debug_assertions))]
        let _ = ctx;
    }
}

/// `TimeTicks::since_origin().InMicroseconds()`, as an integer.
fn ticks_micros(ticks: TimeTicks) -> i64 {
    ticks.since_origin().in_micros()
}

impl Default for BeginFrameArgs {
    fn default() -> Self {
        Self::new()
    }
}

/// `BeginFrameAck`: a client's answer to a BeginFrame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BeginFrameAck {
    /// The BeginFrame that is acknowledged.
    pub frame_id: BeginFrameId,
    /// The `trace_id` of the BeginFrame that is acknowledged.
    pub trace_id: i64,
    /// True if the observer has produced damage.
    pub has_damage: bool,
}

impl Default for BeginFrameAck {
    fn default() -> Self {
        Self {
            frame_id: BeginFrameId::default(),
            trace_id: -1,
            has_damage: false,
        }
    }
}

impl BeginFrameAck {
    /// Constructs an instance as a response to the specified BeginFrameArgs.
    pub fn from_args(args: &BeginFrameArgs, has_damage: bool) -> Self {
        Self {
            frame_id: args.frame_id,
            trace_id: args.trace_id,
            has_damage,
        }
    }

    /// Constructs an instance with `trace_id` -1.
    ///
    /// # Panics
    ///
    /// Debug builds panic when `sequence_number` is the invalid frame number.
    pub fn new(source_id: u64, sequence_number: u64, has_damage: bool) -> Self {
        Self::with_trace_id(source_id, sequence_number, has_damage, -1)
    }

    /// Constructs an instance with a trace id.
    ///
    /// # Panics
    ///
    /// Debug builds panic when `sequence_number` is the invalid frame number.
    pub fn with_trace_id(
        source_id: u64,
        sequence_number: u64,
        has_damage: bool,
        trace_id: i64,
    ) -> Self {
        let frame_id = BeginFrameId::new(source_id, sequence_number);
        debug_assert!(frame_id.is_sequence_valid());
        Self {
            frame_id,
            trace_id,
            has_damage,
        }
    }

    /// `CreateManualAckWithDamage`: for clients that produce a CompositorFrame
    /// without a prior BeginFrame.
    pub fn create_manual_ack_with_damage() -> Self {
        Self::new(
            BeginFrameArgs::K_MANUAL_SOURCE_ID,
            BeginFrameArgs::K_STARTING_FRAME_NUMBER,
            true,
        )
    }

    /// `AsValueInto`.
    pub fn as_value_into(&self, dict: &mut Dict) {
        dict.insert(
            "source_id".into(),
            Value::Int(self.frame_id.source_id as i32),
        );
        dict.insert(
            "sequence_number".into(),
            Value::Int(self.frame_id.sequence_number as i32),
        );
        dict.insert("has_damage".into(), Value::Bool(self.has_damage));
        dict.insert("trace_id".into(), Value::Int(self.trace_id as i32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const K1_USEC: TimeDelta = TimeDelta::from_micros(1);
    const K2_USEC: TimeDelta = TimeDelta::from_micros(2);
    const K3_USEC: TimeDelta = TimeDelta::from_micros(3);

    /// `CreateBeginFrameArgsForTesting(location, source_id, sequence_number)`
    /// from components/viz/test/begin_frame_args_test.cc, with the frame time
    /// given (the C++ takes `TimeTicks::Now()`).
    fn create_with_frame_time(
        source_id: u64,
        sequence_number: u64,
        frame_time: TimeTicks,
    ) -> BeginFrameArgs {
        let interval = BeginFrameArgs::default_interval();
        BeginFrameArgs::create(
            "test",
            source_id,
            sequence_number,
            frame_time,
            frame_time + interval - BeginFrameArgs::default_estimated_display_draw_time(interval),
            interval,
            BeginFrameArgsType::Normal,
            TimeDelta::ZERO,
        )
    }

    /// The `int64_t` overload of `CreateBeginFrameArgsForTesting`.
    fn create_micros(
        source_id: u64,
        sequence_number: u64,
        frame_time: i64,
        deadline: i64,
        interval: i64,
        r#type: BeginFrameArgsType,
        unthrottled_interval: i64,
    ) -> BeginFrameArgs {
        BeginFrameArgs::create(
            "test",
            source_id,
            sequence_number,
            TimeTicks::from_origin(TimeDelta::from_micros(frame_time)),
            TimeTicks::from_origin(TimeDelta::from_micros(deadline)),
            TimeDelta::from_micros(interval),
            r#type,
            TimeDelta::from_micros(unthrottled_interval),
        )
    }

    fn at(micros: i64) -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }

    /// `operator==` of components/viz/test/begin_frame_args_test.cc. It
    /// compares the type, the frame id, the times, the intervals and the
    /// number of throttled frames, and not the other fields.
    fn args_equal(lhs: &BeginFrameArgs, rhs: &BeginFrameArgs) -> bool {
        lhs.r#type == rhs.r#type
            && lhs.frame_id == rhs.frame_id
            && lhs.frame_time == rhs.frame_time
            && lhs.deadline == rhs.deadline
            && lhs.interval == rhs.interval
            && lhs.unthrottled_interval == rhs.unthrottled_interval
            && lhs.frames_throttled_since_last == rhs.frames_throttled_since_last
    }

    /// `PrintTo` of components/viz/test/begin_frame_args_test.cc.
    fn print_to(args: &BeginFrameArgs) -> String {
        format!(
            "BeginFrameArgs({}, {}, {}, {}, {}, {}us, {}us (unthrottled), {})",
            args.r#type.type_to_string(),
            args.frame_id.source_id,
            args.frame_id.sequence_number,
            args.frame_time.since_origin().in_micros(),
            args.deadline.since_origin().in_micros(),
            args.interval.in_micros(),
            args.unthrottled_interval.in_micros(),
            args.frames_throttled_since_last,
        )
    }

    #[test]
    fn helpers() {
        // Quick create methods work.
        let args0 = create_with_frame_time(0, 1, TimeTicks::default());
        assert!(args0.is_valid());

        let args1 = create_micros(0, 1, 0, 0, -1, BeginFrameArgsType::Normal, -1);
        assert!(!args1.is_valid());

        let args2 = create_micros(123, 10, 1, 2, 3, BeginFrameArgsType::Normal, -1);
        assert!(args2.is_valid());
        assert_eq!(123, args2.frame_id.source_id);
        assert_eq!(10, args2.frame_id.sequence_number);
        assert_eq!(K1_USEC, args2.frame_time.since_origin());
        assert_eq!(K2_USEC, args2.deadline.since_origin());
        assert_eq!(K3_USEC, args2.interval);
        assert_eq!(BeginFrameArgsType::Normal, args2.r#type);
        assert_eq!(0, args2.frames_throttled_since_last);

        let args4 = create_micros(234, 20, 1, 2, 3, BeginFrameArgsType::Missed, -1);
        assert!(args4.is_valid());
        assert_eq!(234, args4.frame_id.source_id);
        assert_eq!(20, args4.frame_id.sequence_number);
        assert_eq!(K1_USEC, args4.frame_time.since_origin());
        assert_eq!(K2_USEC, args4.deadline.since_origin());
        assert_eq!(K3_USEC, args4.interval);
        assert_eq!(BeginFrameArgsType::Missed, args4.r#type);
        assert_eq!(0, args4.frames_throttled_since_last);

        // operator==: equal values compare equal, and each differing field
        // makes them unequal.
        assert!(args_equal(
            &create_micros(123, 20, 4, 5, 6, BeginFrameArgsType::Normal, -1),
            &create_micros(123, 20, 4, 5, 6, BeginFrameArgsType::Normal, -1)
        ));
        assert!(!args_equal(
            &create_micros(123, 30, 7, 8, 9, BeginFrameArgsType::Missed, -1),
            &create_micros(123, 30, 7, 8, 9, BeginFrameArgsType::Normal, -1)
        ));
        assert!(!args_equal(
            &create_micros(123, 30, 4, 5, 6, BeginFrameArgsType::Normal, -1),
            &create_micros(123, 30, 7, 8, 9, BeginFrameArgsType::Normal, -1)
        ));
        assert!(!args_equal(
            &create_micros(123, 30, 7, 8, 9, BeginFrameArgsType::Normal, -1),
            &create_micros(123, 40, 7, 8, 9, BeginFrameArgsType::Normal, -1)
        ));
        assert!(!args_equal(
            &create_micros(123, 30, 7, 8, 9, BeginFrameArgsType::Normal, -1),
            &create_micros(234, 30, 7, 8, 9, BeginFrameArgsType::Normal, -1)
        ));

        // operator<< and PrintTo.
        assert_eq!(
            "BeginFrameArgs(NORMAL, 0, 1, 0, 0, -1us, -1us (unthrottled), 0)",
            print_to(&args1)
        );
        assert_eq!(
            "BeginFrameArgs(NORMAL, 123, 10, 1, 2, 3us, 3us (unthrottled), 0)",
            print_to(&args2)
        );
    }

    #[test]
    fn as_protozero_into_writes_every_field() {
        #[derive(Default)]
        struct Recorder {
            calls: Vec<String>,
        }
        impl BeginFrameArgsV2Writer for Recorder {
            fn set_type(&mut self, value: BeginFrameArgsV2Type) {
                self.calls.push(format!("type={value:?}"));
            }
            fn set_source_id(&mut self, value: u64) {
                self.calls.push(format!("source_id={value}"));
            }
            fn set_sequence_number(&mut self, value: u64) {
                self.calls.push(format!("sequence_number={value}"));
            }
            fn set_frames_throttled_since_last(&mut self, value: u64) {
                self.calls.push(format!("throttled={value}"));
            }
            fn set_frame_time_us(&mut self, value: i64) {
                self.calls.push(format!("frame_time_us={value}"));
            }
            fn set_deadline_us(&mut self, value: i64) {
                self.calls.push(format!("deadline_us={value}"));
            }
            fn set_interval_delta_us(&mut self, value: i64) {
                self.calls.push(format!("interval_us={value}"));
            }
            fn set_unthrottled_interval_delta_us(&mut self, value: i64) {
                self.calls.push(format!("unthrottled_us={value}"));
            }
            fn set_on_critical_path(&mut self, value: bool) {
                self.calls.push(format!("critical={value}"));
            }
            fn set_animate_only(&mut self, value: bool) {
                self.calls.push(format!("animate_only={value}"));
            }
            fn set_source_location_iid(&mut self, value: u64) {
                self.calls.push(format!("iid={value}"));
            }
        }
        struct Interner;
        impl EventContextInterner for Interner {
            fn intern_source_location(&mut self, location: &str) -> u64 {
                assert_eq!("test", location);
                7
            }
        }

        let args = create_micros(123, 10, 1, 2, 3, BeginFrameArgsType::Missed, -1);
        let mut recorder = Recorder::default();
        args.as_protozero_into(&mut Interner, &mut recorder);
        let mut expected = vec![
            "type=Missed",
            "source_id=123",
            "sequence_number=10",
            "throttled=0",
            "frame_time_us=1",
            "deadline_us=2",
            "interval_us=3",
            "unthrottled_us=3",
            "critical=true",
            "animate_only=false",
        ];
        // The source location is written in debug builds only.
        #[cfg(debug_assertions)]
        const TRAILING: &[&str] = &["iid=7"];
        #[cfg(not(debug_assertions))]
        const TRAILING: &[&str] = &[];
        expected.extend_from_slice(TRAILING);
        assert_eq!(expected, recorder.calls);
    }

    #[test]
    fn possible_deadline_timeline_data() {
        #[derive(Default)]
        struct Timeline {
            values: Vec<i64>,
        }
        impl FrameTimelineWriter for Timeline {
            fn set_vsync_id(&mut self, value: i64) {
                self.values.push(value);
            }
            fn set_latch_delta_us(&mut self, value: i64) {
                self.values.push(value);
            }
            fn set_present_delta_us(&mut self, value: i64) {
                self.values.push(value);
            }
        }
        let mut timeline = Timeline::default();
        PossibleDeadline::new(7, K2_USEC, K3_USEC).set_trace_timeline_data(&mut timeline);
        assert_eq!(vec![7, 2, 3], timeline.values);
    }

    #[test]
    fn as_value_matches_to_string() {
        let args = create_micros(0, 1, 0, 0, -1, BeginFrameArgsType::Normal, -1);
        let mut dict = Dict::new();
        args.as_value_into(&mut dict);
        assert_eq!(dict, args.as_value());
        assert_eq!(Value::Dict(dict).to_json(), args.to_string_json());
    }

    #[test]
    fn to_string_of_invalid_args() {
        let args1 = create_micros(0, 1, 0, 0, -1, BeginFrameArgsType::Normal, -1);
        let text = args1.to_string_json();
        assert!(text.contains("\"subtype\":\"NORMAL\""), "{text}");
        assert!(text.contains("\"interval_us\":-1"), "{text}");
    }

    #[test]
    fn create() {
        // BeginFrames are not valid by default.
        let args1 = BeginFrameArgs::new();
        assert!(!args1.is_valid());
        assert!(args1.on_critical_path);
        assert!(!args1.animate_only);

        let args2 = BeginFrameArgs::create(
            "test",
            123,
            10,
            TimeTicks::default() + K1_USEC,
            TimeTicks::default() + K2_USEC,
            K3_USEC,
            BeginFrameArgsType::Normal,
            TimeDelta::ZERO,
        );
        assert!(args2.is_valid());
        assert!(args2.on_critical_path);
        assert!(!args2.animate_only);
        assert_eq!(123, args2.frame_id.source_id);
        assert_eq!(10, args2.frame_id.sequence_number);
        assert_eq!(K1_USEC, args2.frame_time.since_origin());
        assert_eq!(K2_USEC, args2.deadline.since_origin());
        assert_eq!(K3_USEC, args2.interval);
        assert_eq!(BeginFrameArgsType::Normal, args2.r#type);
        assert_eq!(0, args2.frames_throttled_since_last);
    }

    #[test]
    fn location() {
        let args = create_with_frame_time(0, 1, TimeTicks::default());
        assert_eq!("test", args.created_from);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn invalid_unthrottled_interval() {
        // 25 ms is more than 1.5 times the 16 ms interval.
        let _ = BeginFrameArgs::create(
            "test",
            0,
            BeginFrameArgs::K_STARTING_FRAME_NUMBER,
            TimeTicks::default(),
            TimeTicks::default(),
            TimeDelta::from_micros(16_000),
            BeginFrameArgsType::Normal,
            TimeDelta::from_micros(25_000),
        );
    }

    #[test]
    fn constants() {
        assert_eq!(16_666, BeginFrameArgs::default_interval().in_micros());
        assert_eq!(TimeDelta::ZERO, BeginFrameArgs::min_interval());
        assert_eq!(
            5_555,
            BeginFrameArgs::default_estimated_display_draw_time(BeginFrameArgs::default_interval())
                .in_micros()
        );
        assert_eq!(u32::MAX as u64, BeginFrameArgs::K_MANUAL_SOURCE_ID);
        assert_eq!(at(0), TimeTicks::default());
    }

    #[test]
    fn type_to_string() {
        assert_eq!("INVALID", BeginFrameArgsType::Invalid.type_to_string());
        assert_eq!("NORMAL", BeginFrameArgsType::Normal.type_to_string());
        assert_eq!("MISSED", BeginFrameArgsType::Missed.type_to_string());
    }

    #[test]
    fn begin_frame_id_ordering_and_sequence() {
        let a = BeginFrameId::new(1, 5);
        assert!(BeginFrameId::new(1, 6).is_next_in_sequence_to(&a));
        assert!(!BeginFrameId::new(1, 5).is_next_in_sequence_to(&a));
        assert!(!BeginFrameId::new(2, 6).is_next_in_sequence_to(&a));
        assert!(!BeginFrameId::default().is_sequence_valid());
        assert!(a.is_sequence_valid());
        assert!(BeginFrameId::new(1, 0) < BeginFrameId::new(1, 1));
        assert!(BeginFrameId::new(1, 9) < BeginFrameId::new(2, 0));
    }

    #[test]
    fn possible_deadlines() {
        let empty = PossibleDeadlines::default();
        assert!(empty.empty());
        assert_eq!(0, empty.size());
        assert!(empty.get_os_preferred_deadline().is_none());

        let deadlines = PossibleDeadlines::new(
            1,
            vec![
                PossibleDeadline::new(7, K1_USEC, K2_USEC),
                PossibleDeadline::new(8, K2_USEC, K3_USEC),
            ],
        );
        assert!(!deadlines.empty());
        assert_eq!(2, deadlines.size());
        assert_eq!(1, deadlines.os_preferred_index());
        assert_eq!(
            Some(&PossibleDeadline::new(8, K2_USEC, K3_USEC)),
            deadlines.get_os_preferred_deadline()
        );
        assert_eq!(
            Some(&PossibleDeadline::new(7, K1_USEC, K2_USEC)),
            deadlines.get_deadline_by_index(0)
        );
        assert!(deadlines.get_deadline_by_index(2).is_none());
    }

    #[test]
    #[should_panic]
    fn possible_deadlines_preferred_index_out_of_range() {
        let _ = PossibleDeadlines::new(1, vec![PossibleDeadline::new(7, K1_USEC, K2_USEC)]);
    }

    #[test]
    fn ack_from_args_and_manual_ack() {
        let args = create_micros(12, 34, 0, 0, 1000, BeginFrameArgsType::Normal, -1);
        let ack = BeginFrameAck::from_args(&args, true);
        assert_eq!(args.frame_id, ack.frame_id);
        assert_eq!(args.trace_id, ack.trace_id);
        assert!(ack.has_damage);

        let manual = BeginFrameAck::create_manual_ack_with_damage();
        assert_eq!(
            BeginFrameArgs::K_MANUAL_SOURCE_ID,
            manual.frame_id.source_id
        );
        assert_eq!(
            BeginFrameArgs::K_STARTING_FRAME_NUMBER,
            manual.frame_id.sequence_number
        );
        assert!(manual.has_damage);
        assert_eq!(-1, manual.trace_id);

        let default = BeginFrameAck::default();
        assert_eq!(BeginFrameId::default(), default.frame_id);
        assert_eq!(-1, default.trace_id);
        assert!(!default.has_damage);
    }

    #[test]
    fn ack_as_value() {
        let ack = BeginFrameAck::with_trace_id(5, 6, true, 9);
        let mut dict = Dict::new();
        ack.as_value_into(&mut dict);
        assert_eq!(Some(&Value::Int(5)), dict.get("source_id"));
        assert_eq!(Some(&Value::Int(6)), dict.get("sequence_number"));
        assert_eq!(Some(&Value::Bool(true)), dict.get("has_damage"));
        assert_eq!(Some(&Value::Int(9)), dict.get("trace_id"));
    }
}
