// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/openscreen_platform/event_trace_logging_platform.{h,cc}`.
//!
//! The C++ class is the platform that Open Screen logs through, and it is
//! backed by Chrome's `TRACE_EVENT` macros and by perfetto's track event
//! session observers. Neither is in the source tree of this crate, and
//! neither is Open Screen's own trace API. They are the [`TraceBackend`]
//! trait here: the trace macros, the session observers, the
//! `openscreen::StartTracing` and `openscreen::StopTracing` calls, the Open
//! Screen clock and the text that Open Screen gives to its events and error
//! codes.
//!
//! The platform is registered with the backend while a trace session records
//! the "openscreen" category, and is removed when the category stops being
//! recorded, as in the C++ code. The backend holds the platform only weakly,
//! so the platform and the backend do not keep each other alive.
//!
//! `openscreen::TraceCategory` and `openscreen::Error::Code` are not in the
//! tree, so [`TraceCategory`] and [`ErrorCode`] name only the values that the
//! C++ tests use. The text of the codes comes from the backend.
//!
//! [`EventTraceLoggingPlatform::get_instance`] keeps one platform per thread,
//! in a `thread_local!`, because the platform holds `Rc`s.

use std::cell::RefCell;
use std::ops::{Add, Sub};
use std::rc::{Rc, Weak};

use chromium_base::time::{TimeDelta, TimeTicks};

/// `kOpenscreenTraceLoggingCategory`: every Open Screen category is recorded
/// under this one Chrome category.
pub const OPENSCREEN_TRACE_LOGGING_CATEGORY: &str = "openscreen";

/// `openscreen::TraceCategory`, with the values that the C++ tests use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceCategory {
    Any,
    Sender,
    Receiver,
}

/// `openscreen::Error::Code`, with the values that the C++ tests use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    None,
    ParameterInvalid,
}

/// `openscreen::FlowType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowType {
    FlowBegin,
    FlowStep,
    FlowEnd,
}

/// `openscreen::Clock::time_point`: microseconds since the origin of
/// `base::TimeTicks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ClockTimePoint(i64);

impl ClockTimePoint {
    /// A time point that is `micros` microseconds after the origin.
    pub const fn from_micros(micros: i64) -> Self {
        Self(micros)
    }

    /// The microseconds since the origin.
    pub const fn micros(self) -> i64 {
        self.0
    }

    /// `ToTimeTicks`: the inverse of `openscreen::Clock::now()`, which counts
    /// the microseconds since the `base::TimeTicks` origin.
    pub fn to_time_ticks(self) -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_micros(self.0))
    }
}

impl Add<TimeDelta> for ClockTimePoint {
    type Output = ClockTimePoint;

    fn add(self, delta: TimeDelta) -> ClockTimePoint {
        ClockTimePoint(self.0.saturating_add(delta.in_micros()))
    }
}

impl Sub<TimeDelta> for ClockTimePoint {
    type Output = ClockTimePoint;

    fn sub(self, delta: TimeDelta) -> ClockTimePoint {
        ClockTimePoint(self.0.saturating_sub(delta.in_micros()))
    }
}

impl Sub for ClockTimePoint {
    type Output = TimeDelta;

    fn sub(self, other: ClockTimePoint) -> TimeDelta {
        TimeDelta::from_micros(self.0.saturating_sub(other.0))
    }
}

/// `openscreen::TraceEvent::ids`. Only the current ID is used by the platform.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TraceIds {
    /// The ID of the event. It is the track of async events.
    pub current: u64,
}

/// `openscreen::TraceEvent`, the fields that the platform reads.
#[derive(Clone, Debug, PartialEq)]
pub struct TraceEvent {
    /// The category of the event.
    pub category: TraceCategory,
    /// The time at which the event started.
    pub start_time: ClockTimePoint,
    /// The name of the event. Open Screen passes string literals.
    pub name: &'static str,
    /// The IDs of the event.
    pub ids: TraceIds,
    /// The flow IDs of the event, which Open Screen chooses.
    pub flow_ids: Vec<u64>,
    /// Named arguments. Open Screen passes string literals as the names.
    pub arguments: Vec<(&'static str, String)>,
    /// The error code of the event.
    pub result: ErrorCode,
}

impl TraceEvent {
    /// Creates an event with no IDs, flows, arguments or error.
    pub fn new(category: TraceCategory, start_time: ClockTimePoint, name: &'static str) -> Self {
        Self {
            category,
            start_time,
            name,
            ids: TraceIds::default(),
            flow_ids: Vec::new(),
            arguments: Vec::new(),
            result: ErrorCode::None,
        }
    }
}

/// `openscreen::TraceLoggingPlatform`: the platform that Open Screen sends its
/// trace events to while it has a destination.
pub trait TraceLoggingPlatform {
    /// Whether events of `category` are recorded.
    fn is_trace_logging_enabled(&self, category: TraceCategory) -> bool;

    /// Logs an event that ended at `end_time`.
    fn log_trace(&self, event: TraceEvent, end_time: ClockTimePoint);

    /// Logs the start of an async event.
    fn log_async_start(&self, event: TraceEvent);

    /// Logs the end of an async event.
    fn log_async_end(&self, event: TraceEvent);

    /// Logs a flow event.
    fn log_flow(&self, event: TraceEvent, flow_type: FlowType);
}

/// A value of a debug annotation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebugValue {
    /// A string value.
    Str(String),
    /// An unsigned integer value.
    Uint(u64),
}

/// One item of the context of a trace event, in the order that the C++
/// lambdas and arguments add them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContextItem {
    /// A flow step or end, `perfetto::Flow::Global` or
    /// `perfetto::TerminatingFlow::Global`.
    Flow { id: u64, terminating: bool },
    /// A debug annotation.
    Debug { name: String, value: DebugValue },
}

/// A record that the backend receives from the platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TraceRecord {
    /// `TRACE_EVENT_INSTANT`, with the timestamp if one is given.
    Instant {
        category: &'static str,
        name: &'static str,
        timestamp: Option<TimeTicks>,
        items: Vec<ContextItem>,
    },
    /// `TRACE_EVENT_BEGIN` on the track `track`.
    AsyncBegin {
        category: &'static str,
        name: &'static str,
        track: u64,
        items: Vec<ContextItem>,
    },
    /// `TRACE_EVENT_END` on the track `track`.
    AsyncEnd {
        category: &'static str,
        track: u64,
        items: Vec<ContextItem>,
    },
}

/// The arguments that a trace session end gives to its observers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionStopArgs {
    /// The categories that are still recorded after the session stops.
    pub enabled_categories: Vec<String>,
}

impl SessionStopArgs {
    /// `base::trace_event::IsCategoryEnabledOnStop`: whether another session
    /// still records `category`.
    pub fn is_category_enabled_on_stop(&self, category: &str) -> bool {
        self.enabled_categories
            .iter()
            .any(|enabled| enabled == category)
    }
}

/// `base::trace_event::TraceSessionObserver`.
pub trait TraceSessionObserver {
    /// A trace session started.
    fn on_start(&self);

    /// A trace session stopped.
    fn on_stop(&self, args: &SessionStopArgs);
}

/// The trace system, as the platform sees it: Chrome's `TRACE_EVENT` macros,
/// the perfetto session observers, and the Open Screen calls.
pub trait TraceBackend {
    /// `TRACE_EVENT_CATEGORY_ENABLED`.
    fn category_enabled(&self, category: &str) -> bool;

    /// Records `TRACE_EVENT_INSTANT`. The backend records it only if
    /// `category` is enabled, as the macro does.
    fn emit_instant(
        &self,
        category: &'static str,
        name: &'static str,
        timestamp: Option<TimeTicks>,
        items: Vec<ContextItem>,
    );

    /// Records `TRACE_EVENT_BEGIN` on `track`.
    fn emit_async_begin(
        &self,
        category: &'static str,
        name: &'static str,
        track: u64,
        items: Vec<ContextItem>,
    );

    /// Records `TRACE_EVENT_END` on `track`.
    fn emit_async_end(&self, category: &'static str, track: u64, items: Vec<ContextItem>);

    /// `base::TrackEvent::AddSessionObserver`.
    fn add_session_observer(&self, observer: Weak<dyn TraceSessionObserver>);

    /// `base::TrackEvent::RemoveSessionObserver`.
    fn remove_session_observer(&self, observer: &Weak<dyn TraceSessionObserver>);

    /// `openscreen::StartTracing`: sends Open Screen's events to `destination`.
    fn start_openscreen_tracing(&self, destination: Weak<dyn TraceLoggingPlatform>);

    /// `openscreen::StopTracing`: Open Screen has no destination any more.
    fn stop_openscreen_tracing(&self);

    /// `openscreen::CurrentTracingDestination`: the destination that Open
    /// Screen sends its events to, if any.
    fn openscreen_destination(&self) -> Option<Weak<dyn TraceLoggingPlatform>>;

    /// `openscreen::Clock::now()`.
    fn openscreen_now(&self) -> ClockTimePoint;

    /// `openscreen::TraceEvent::ToString()`.
    fn openscreen_event_to_string(&self, event: &TraceEvent) -> String;

    /// `openscreen::ToString(openscreen::Error::Code)`.
    fn openscreen_error_to_string(&self, code: ErrorCode) -> String;
}

/// `EventTraceLoggingPlatform`: the trace logging platform of Open Screen.
pub struct EventTraceLoggingPlatform {
    backend: Rc<dyn TraceBackend>,
    /// The platform itself, for registration with the backend.
    this: Weak<EventTraceLoggingPlatform>,
}

thread_local! {
    static INSTANCE: RefCell<Option<Rc<EventTraceLoggingPlatform>>> =
        const { RefCell::new(None) };
}

impl EventTraceLoggingPlatform {
    /// Creates the platform and registers it as a session observer of
    /// `backend`. If a session already records the category, Open Screen's
    /// tracing starts at once, as in the C++ constructor.
    pub fn new(backend: Rc<dyn TraceBackend>) -> Rc<Self> {
        let platform = Rc::new_cyclic(|this| Self {
            backend: Rc::clone(&backend),
            this: this.clone(),
        });
        let observer: Weak<dyn TraceSessionObserver> = platform.this.clone();
        platform.backend.add_session_observer(observer);
        platform.maybe_start_tracing();
        platform
    }

    /// `GetInstance`: returns the platform of the current thread, creating it
    /// with `backend` on first use. The C++ process has one platform, and its
    /// `NoDestructor` is never destroyed.
    pub fn get_instance(backend: &Rc<dyn TraceBackend>) -> Rc<Self> {
        INSTANCE.with(|slot| {
            let mut slot = slot.borrow_mut();
            if let Some(platform) = slot.as_ref() {
                return Rc::clone(platform);
            }
            let platform = Self::new(Rc::clone(backend));
            *slot = Some(Rc::clone(&platform));
            platform
        })
    }

    /// `MaybeStartTracing`: registers the platform with Open Screen if a
    /// session records the category. Starting again with the same destination
    /// is allowed.
    fn maybe_start_tracing(&self) {
        if self
            .backend
            .category_enabled(OPENSCREEN_TRACE_LOGGING_CATEGORY)
        {
            let destination: Weak<dyn TraceLoggingPlatform> = self.this.clone();
            self.backend.start_openscreen_tracing(destination);
        }
    }

    /// Stops Open Screen's tracing unless another session still records the
    /// category. Called from `on_stop`.
    fn stop_tracing_unless_still_recorded(&self, args: &SessionStopArgs) {
        if !args.is_category_enabled_on_stop(OPENSCREEN_TRACE_LOGGING_CATEGORY) {
            self.backend.stop_openscreen_tracing();
        }
    }
}

impl Drop for EventTraceLoggingPlatform {
    /// `~EventTraceLoggingPlatform`: stops observing sessions and stops Open
    /// Screen's tracing.
    fn drop(&mut self) {
        let observer: Weak<dyn TraceSessionObserver> = self.this.clone();
        self.backend.remove_session_observer(&observer);
        self.backend.stop_openscreen_tracing();
    }
}

impl TraceSessionObserver for EventTraceLoggingPlatform {
    fn on_start(&self) {
        self.maybe_start_tracing();
    }

    fn on_stop(&self, args: &SessionStopArgs) {
        self.stop_tracing_unless_still_recorded(args);
    }
}

/// Adds a string debug annotation to `items`.
fn push_str_arg(items: &mut Vec<ContextItem>, name: &str, value: String) {
    items.push(ContextItem::Debug {
        name: name.to_string(),
        value: DebugValue::Str(value),
    });
}

impl TraceLoggingPlatform for EventTraceLoggingPlatform {
    fn is_trace_logging_enabled(&self, _category: TraceCategory) -> bool {
        // Every Open Screen category is recorded under the one Chrome category.
        self.backend
            .category_enabled(OPENSCREEN_TRACE_LOGGING_CATEGORY)
    }

    fn log_trace(&self, event: TraceEvent, end_time: ClockTimePoint) {
        // The C++ type is size_t, so a negative duration wraps around.
        let total_runtime = (end_time - event.start_time).in_micros() as u64;

        // Chrome's trace system has two fields for the arguments, so the event
        // text and the duration are recorded. The ID hierarchy is left out.
        let mut items = Vec::new();
        push_str_arg(
            &mut items,
            "event",
            self.backend.openscreen_event_to_string(&event),
        );
        push_str_arg(&mut items, "duration", format!("{total_runtime}\u{b5}s"));
        self.backend
            .emit_instant(OPENSCREEN_TRACE_LOGGING_CATEGORY, event.name, None, items);
    }

    fn log_async_start(&self, event: TraceEvent) {
        let mut items = Vec::new();
        push_str_arg(
            &mut items,
            "event",
            self.backend.openscreen_event_to_string(&event),
        );
        self.backend.emit_async_begin(
            OPENSCREEN_TRACE_LOGGING_CATEGORY,
            event.name,
            event.ids.current,
            items,
        );
    }

    fn log_async_end(&self, event: TraceEvent) {
        let mut items = Vec::new();
        push_str_arg(
            &mut items,
            "event",
            self.backend.openscreen_event_to_string(&event),
        );
        self.backend
            .emit_async_end(OPENSCREEN_TRACE_LOGGING_CATEGORY, event.ids.current, items);
    }

    fn log_flow(&self, event: TraceEvent, flow_type: FlowType) {
        // The flow IDs are global IDs, used without change. The event is
        // written at the time that Open Screen recorded.
        let terminating = flow_type == FlowType::FlowEnd;
        let mut items = Vec::new();
        for &flow_id in &event.flow_ids {
            items.push(ContextItem::Flow {
                id: flow_id,
                terminating,
            });
            items.push(ContextItem::Debug {
                name: "flow_id".to_string(),
                value: DebugValue::Uint(flow_id),
            });
        }
        for (name, value) in &event.arguments {
            items.push(ContextItem::Debug {
                name: (*name).to_string(),
                value: DebugValue::Str(value.clone()),
            });
        }
        if event.result != ErrorCode::None {
            push_str_arg(
                &mut items,
                "result",
                self.backend.openscreen_error_to_string(event.result),
            );
        }
        self.backend.emit_instant(
            OPENSCREEN_TRACE_LOGGING_CATEGORY,
            event.name,
            Some(event.start_time.to_time_ticks()),
            items,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// The time that the fake clock reports: one second after the origin.
    const NOW_MICROS: i64 = 1_000_000;

    /// A backend that records what the platform sends, and simulates trace
    /// sessions. The Open Screen text of events is a fixed string, and the text
    /// of error codes is their name.
    struct FakeBackend {
        /// The categories of the running sessions.
        enabled: RefCell<Vec<String>>,
        observers: RefCell<Vec<Weak<dyn TraceSessionObserver>>>,
        destination: RefCell<Option<Weak<dyn TraceLoggingPlatform>>>,
        records: RefCell<Vec<TraceRecord>>,
    }

    impl FakeBackend {
        fn new() -> Rc<Self> {
            Rc::new(Self {
                enabled: RefCell::new(Vec::new()),
                observers: RefCell::new(Vec::new()),
                destination: RefCell::new(None),
                records: RefCell::new(Vec::new()),
            })
        }

        /// Starts a session that records `categories`, and tells the observers.
        fn start_session(&self, categories: &[&str]) {
            self.enabled
                .borrow_mut()
                .extend(categories.iter().map(|c| c.to_string()));
            // The observers are called without a borrow held.
            let observers: Vec<_> = self.observers.borrow().clone();
            for observer in observers {
                if let Some(observer) = observer.upgrade() {
                    observer.on_start();
                }
            }
        }

        /// Stops the running session, and tells the observers. Nothing else
        /// records any category.
        fn stop_session(&self) {
            self.enabled.borrow_mut().clear();
            let args = SessionStopArgs::default();
            let observers: Vec<_> = self.observers.borrow().clone();
            for observer in observers {
                if let Some(observer) = observer.upgrade() {
                    observer.on_stop(&args);
                }
            }
        }

        fn records(&self) -> Vec<TraceRecord> {
            self.records.borrow().clone()
        }
    }

    impl TraceBackend for FakeBackend {
        fn category_enabled(&self, category: &str) -> bool {
            self.enabled.borrow().iter().any(|c| c == category)
        }

        fn emit_instant(
            &self,
            category: &'static str,
            name: &'static str,
            timestamp: Option<TimeTicks>,
            items: Vec<ContextItem>,
        ) {
            if self.category_enabled(category) {
                self.records.borrow_mut().push(TraceRecord::Instant {
                    category,
                    name,
                    timestamp,
                    items,
                });
            }
        }

        fn emit_async_begin(
            &self,
            category: &'static str,
            name: &'static str,
            track: u64,
            items: Vec<ContextItem>,
        ) {
            if self.category_enabled(category) {
                self.records.borrow_mut().push(TraceRecord::AsyncBegin {
                    category,
                    name,
                    track,
                    items,
                });
            }
        }

        fn emit_async_end(&self, category: &'static str, track: u64, items: Vec<ContextItem>) {
            if self.category_enabled(category) {
                self.records.borrow_mut().push(TraceRecord::AsyncEnd {
                    category,
                    track,
                    items,
                });
            }
        }

        fn add_session_observer(&self, observer: Weak<dyn TraceSessionObserver>) {
            self.observers.borrow_mut().push(observer);
        }

        fn remove_session_observer(&self, observer: &Weak<dyn TraceSessionObserver>) {
            self.observers
                .borrow_mut()
                .retain(|o| !Weak::ptr_eq(o, observer));
        }

        fn start_openscreen_tracing(&self, destination: Weak<dyn TraceLoggingPlatform>) {
            *self.destination.borrow_mut() = Some(destination);
        }

        fn stop_openscreen_tracing(&self) {
            *self.destination.borrow_mut() = None;
        }

        fn openscreen_destination(&self) -> Option<Weak<dyn TraceLoggingPlatform>> {
            self.destination.borrow().clone()
        }

        fn openscreen_now(&self) -> ClockTimePoint {
            ClockTimePoint::from_micros(NOW_MICROS)
        }

        fn openscreen_event_to_string(&self, event: &TraceEvent) -> String {
            format!("event:{}", event.name)
        }

        fn openscreen_error_to_string(&self, code: ErrorCode) -> String {
            format!("{code:?}")
        }
    }

    fn milliseconds(ms: i64) -> TimeDelta {
        TimeDelta::from_millis(ms)
    }

    fn make_flow_event(name: &'static str, start_time: ClockTimePoint, flow_id: u64) -> TraceEvent {
        let mut event = TraceEvent::new(TraceCategory::Sender, start_time, name);
        event.flow_ids.push(flow_id);
        event
    }

    /// The flow links that the trace processor would make: a flow event links
    /// to the previous event of the same flow ID, and a terminating event
    /// ends the flow. Returns (from name, to name, delta in nanoseconds).
    fn flow_links(records: &[TraceRecord]) -> Vec<(&'static str, &'static str, i64)> {
        let mut open: HashMap<u64, (&'static str, Option<TimeTicks>)> = HashMap::new();
        let mut links = Vec::new();
        for record in records {
            let TraceRecord::Instant {
                name,
                timestamp,
                items,
                ..
            } = record
            else {
                continue;
            };
            for item in items {
                let ContextItem::Flow { id, terminating } = item else {
                    continue;
                };
                if let Some((from_name, from_ts)) = open.get(id).copied() {
                    let delta = match (from_ts, *timestamp) {
                        (Some(from), Some(to)) => (to - from).in_micros() * 1000,
                        _ => 0,
                    };
                    links.push((from_name, *name, delta));
                }
                if *terminating {
                    open.remove(id);
                } else {
                    open.insert(*id, (*name, *timestamp));
                }
            }
        }
        links
    }

    fn make_platform() -> (Rc<FakeBackend>, Rc<EventTraceLoggingPlatform>) {
        let backend = FakeBackend::new();
        let platform = EventTraceLoggingPlatform::new(Rc::clone(&backend) as Rc<dyn TraceBackend>);
        (backend, platform)
    }

    #[test]
    fn log_flow_links_events_with_the_same_id() {
        let (backend, platform) = make_platform();
        backend.start_session(&[OPENSCREEN_TRACE_LOGGING_CATEGORY]);

        const FLOW_ID: u64 = 0x4000_1234_0000_5678;
        let start = backend.openscreen_now() - milliseconds(10);

        platform.log_flow(
            make_flow_event("Frame.Begin", start, FLOW_ID),
            FlowType::FlowBegin,
        );
        platform.log_flow(
            make_flow_event("Frame.Step", start + milliseconds(2), FLOW_ID),
            FlowType::FlowStep,
        );
        platform.log_flow(
            make_flow_event("Frame.End", start + milliseconds(3), FLOW_ID),
            FlowType::FlowEnd,
        );
        // The end of the flow terminates it, so a later event with the same ID
        // is not linked to it.
        platform.log_flow(
            make_flow_event("Frame.AfterEnd", start + milliseconds(4), FLOW_ID),
            FlowType::FlowStep,
        );

        // The deltas show that the events use the times that Open Screen
        // recorded. They are in nanoseconds, as the trace processor reports.
        assert_eq!(
            flow_links(&backend.records()),
            vec![
                ("Frame.Begin", "Frame.Step", 2_000_000),
                ("Frame.Step", "Frame.End", 1_000_000),
            ]
        );
    }

    #[test]
    fn log_flow_records_flow_id_and_arguments() {
        let (backend, platform) = make_platform();
        backend.start_session(&[OPENSCREEN_TRACE_LOGGING_CATEGORY]);

        let mut event = make_flow_event("Frame.Enqueued", backend.openscreen_now(), 1234);
        event.arguments.push(("frame_id", "42".to_string()));
        event.result = ErrorCode::ParameterInvalid;
        platform.log_flow(event, FlowType::FlowStep);

        let records = backend.records();
        assert_eq!(records.len(), 1);
        let TraceRecord::Instant {
            name,
            timestamp,
            items,
            ..
        } = &records[0]
        else {
            panic!("expected an instant event, got {:?}", records[0]);
        };
        assert_eq!(*name, "Frame.Enqueued");
        // The event is written at the time that Open Screen recorded, so its
        // duration is zero.
        assert_eq!(*timestamp, Some(backend.openscreen_now().to_time_ticks()));
        assert_eq!(
            *items,
            vec![
                ContextItem::Flow {
                    id: 1234,
                    terminating: false,
                },
                ContextItem::Debug {
                    name: "flow_id".to_string(),
                    value: DebugValue::Uint(1234),
                },
                ContextItem::Debug {
                    name: "frame_id".to_string(),
                    value: DebugValue::Str("42".to_string()),
                },
                ContextItem::Debug {
                    name: "result".to_string(),
                    value: DebugValue::Str("ParameterInvalid".to_string()),
                },
            ]
        );
    }

    #[test]
    fn registers_only_while_category_is_recorded() {
        let (backend, platform) = make_platform();
        // With no trace session, Open Screen has no destination, so its trace
        // macros do no work.
        assert!(!platform.is_trace_logging_enabled(TraceCategory::Any));
        assert!(backend.openscreen_destination().is_none());

        backend.start_session(&[OPENSCREEN_TRACE_LOGGING_CATEGORY]);
        assert!(platform.is_trace_logging_enabled(TraceCategory::Any));
        assert!(platform.is_trace_logging_enabled(TraceCategory::Receiver));
        let destination = backend
            .openscreen_destination()
            .expect("a destination while the category is recorded");
        let as_platform: Weak<dyn TraceLoggingPlatform> = Rc::downgrade(&platform) as _;
        assert!(Weak::ptr_eq(&destination, &as_platform));

        backend.stop_session();
        assert!(!platform.is_trace_logging_enabled(TraceCategory::Any));
        assert!(backend.openscreen_destination().is_none());
    }

    #[test]
    fn ignores_sessions_without_category() {
        let (backend, platform) = make_platform();
        backend.start_session(&["media"]);
        assert!(!platform.is_trace_logging_enabled(TraceCategory::Any));
        assert!(backend.openscreen_destination().is_none());
        backend.stop_session();
    }

    #[test]
    fn platform_registers_when_a_session_is_already_running() {
        let backend = FakeBackend::new();
        backend.start_session(&[OPENSCREEN_TRACE_LOGGING_CATEGORY]);
        let platform = EventTraceLoggingPlatform::new(Rc::clone(&backend) as Rc<dyn TraceBackend>);
        assert!(backend.openscreen_destination().is_some());
        drop(platform);
        // Dropping the platform stops Open Screen's tracing.
        assert!(backend.openscreen_destination().is_none());
    }

    #[test]
    fn log_trace_records_event_and_duration() {
        let (backend, platform) = make_platform();
        backend.start_session(&[OPENSCREEN_TRACE_LOGGING_CATEGORY]);
        let start = ClockTimePoint::from_micros(NOW_MICROS);
        let event = TraceEvent::new(TraceCategory::Sender, start, "Sender.Send");
        platform.log_trace(event, start + TimeDelta::from_micros(1500));

        assert_eq!(
            backend.records(),
            vec![TraceRecord::Instant {
                category: OPENSCREEN_TRACE_LOGGING_CATEGORY,
                name: "Sender.Send",
                timestamp: None,
                items: vec![
                    ContextItem::Debug {
                        name: "event".to_string(),
                        value: DebugValue::Str("event:Sender.Send".to_string()),
                    },
                    ContextItem::Debug {
                        name: "duration".to_string(),
                        value: DebugValue::Str("1500\u{b5}s".to_string()),
                    },
                ],
            }]
        );
    }

    #[test]
    fn get_instance_returns_the_same_platform() {
        let backend: Rc<dyn TraceBackend> = FakeBackend::new();
        let first = EventTraceLoggingPlatform::get_instance(&backend);
        let second = EventTraceLoggingPlatform::get_instance(&backend);
        assert!(Rc::ptr_eq(&first, &second));
    }
}
