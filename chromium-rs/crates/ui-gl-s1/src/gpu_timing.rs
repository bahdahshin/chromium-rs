// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `ui/gl/gpu_timing.h` and `ui/gl/gpu_timing.cc`: GPU timers
//! made with the `GL_EXT_disjoint_timer_query` timer queries, and the clients
//! that create them.
//!
//! The GL calls are the trait [`GpuTimingGl`], which the caller supplies. Each
//! method is one call of the C++ code, with the enum values that it uses.
//! The CPU clock is the caller's [`chromium_base::time::Clock`].
//!
//! The C++ objects are reference counted, and they refer to each other with
//! raw pointers. Here they are `Rc`, and the methods that need the timing
//! object take it as an argument, so that no `Rc` cycle is made.
//!
//! Differences from the C++:
//! - `GPUTimer::Destroy` is the only way to release a timer, as in C++. The
//!   `DCHECK`s are not ported.
//! - Without a `GPUTimingImpl`, a call does nothing, or returns zero or false.
//! - `GPUTimer::GetStartEndTimestamps` returns the pair, and zeros when there
//!   is no result. Its `DCHECK(IsAvailable())` is not run, as in a release
//!   build of the C++ code.
//! - Time differences use wrapping arithmetic.
//! - The GL enum values are not in this slice. The caller maps the calls.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::Clock;

/// The GL calls that the GPU timers make. Each one is the GL call of the same
/// name in `gpu_timing.cc`, with the enum values of that file.
pub trait GpuTimingGl {
    /// `glGenQueries(1, &id)`: a new query object.
    fn gen_query(&self) -> u32;
    /// `glDeleteQueries(1, &id)`.
    fn delete_query(&self, id: u32);
    /// `glBeginQuery(GL_TIME_ELAPSED_EXT, id)`.
    fn begin_time_elapsed_query(&self, id: u32);
    /// `glEndQuery(GL_TIME_ELAPSED_EXT)`.
    fn end_time_elapsed_query(&self);
    /// `glQueryCounter(id, GL_TIMESTAMP_EXT)`.
    fn query_counter_timestamp(&self, id: u32);
    /// `glGetQueryObjectuiv(id, GL_QUERY_RESULT_AVAILABLE)`, as a boolean.
    fn query_result_available(&self, id: u32) -> bool;
    /// `glGetQueryObjectui64v(id, GL_QUERY_RESULT)`: nanoseconds.
    fn query_result_nanoseconds(&self, id: u32) -> u64;
    /// `glGetQueryiv(GL_TIMESTAMP_EXT, GL_QUERY_COUNTER_BITS_EXT)`.
    fn query_timestamp_bits(&self) -> i32;
    /// `glGetIntegerv(GL_GPU_DISJOINT_EXT)`: non-zero after a disjoint.
    fn gpu_disjoint(&self) -> i32;
    /// `glGetInteger64v(GL_TIMESTAMP_EXT)`: the GPU clock, in nanoseconds.
    fn gpu_timestamp_nanoseconds(&self) -> i64;
}

/// `GPUTiming::TimerType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerType {
    /// `kTimerTypeInvalid`.
    Invalid,
    /// `kTimerTypeDisjoint`: `GL_EXT_disjoint_timer_query`.
    Disjoint,
}

/// `NanoToMicro`: the nanoseconds, rounded to microseconds.
pub fn nano_to_micro(nano_seconds: u64) -> i64 {
    const NANOSECONDS_PER_MICROSECOND: u64 = 1000;
    let up = nano_seconds.wrapping_add(NANOSECONDS_PER_MICROSECOND / 2);
    (up / NANOSECONDS_PER_MICROSECOND) as i64
}

/// `QueryResult`: the start and end values of a timer, once they are known.
#[derive(Debug, Default)]
pub struct QueryResult {
    available: Cell<bool>,
    start_value: Cell<i64>,
    end_value: Cell<i64>,
}

impl QueryResult {
    /// `IsAvailable`: whether the end value is known.
    pub fn is_available(&self) -> bool {
        self.available.get()
    }

    /// `GetDelta`: the end value minus the start value.
    pub fn get_delta(&self) -> i64 {
        self.end_value.get().wrapping_sub(self.start_value.get())
    }

    /// `GetStartValue`.
    pub fn get_start_value(&self) -> i64 {
        self.start_value.get()
    }

    /// `GetEndValue`.
    pub fn get_end_value(&self) -> i64 {
        self.end_value.get()
    }

    /// `SetStartValue`.
    pub fn set_start_value(&self, value: i64) {
        self.start_value.set(value);
    }

    /// `SetEndValue`: also makes the result available.
    pub fn set_end_value(&self, value: i64) {
        self.available.set(true);
        self.end_value.set(value);
    }
}

/// The state of a time elapsed query, `TimeElapsedTimerQuery`.
#[derive(Debug, Default)]
pub struct ElapsedQueryState {
    first_top_level_query: Cell<bool>,
    prev_query_end_time: Cell<i64>,
    query_begin_cpu_time: Cell<i64>,
    query_result_start: RefCell<Option<Rc<QueryResult>>>,
    query_result_end: RefCell<Option<Rc<QueryResult>>>,
}

/// The state of a timestamp query, `TimeStampTimerQuery`.
#[derive(Debug, Default)]
pub struct StampQueryState {
    query_result: RefCell<Option<Rc<QueryResult>>>,
}

/// The kind of a [`TimerQuery`], with its own state.
#[derive(Debug)]
pub enum QueryKind {
    /// `TimeElapsedTimerQuery`.
    Elapsed(ElapsedQueryState),
    /// `TimeStampTimerQuery`.
    Stamp(StampQueryState),
}

/// `TimerQuery`: one GL query object, and the time that it measured.
#[derive(Debug)]
pub struct TimerQuery {
    /// The id of the query in the timing object, `timer_query_id_`.
    pub timer_query_id: u32,
    /// The timestamp of the query, which may be estimated.
    time_stamp: Cell<i64>,
    /// The GL query object.
    gl_query_id: u32,
    kind: QueryKind,
}

impl TimerQuery {
    fn new(timing: &GpuTimingImpl, next_id: u32, kind: QueryKind) -> Self {
        Self {
            timer_query_id: next_id,
            time_stamp: Cell::new(0),
            gl_query_id: timing.gl.gen_query(),
            kind,
        }
    }

    /// The timestamp of the query.
    pub fn time_stamp(&self) -> i64 {
        self.time_stamp.get()
    }

    fn elapsed(&self) -> Option<&ElapsedQueryState> {
        match &self.kind {
            QueryKind::Elapsed(state) => Some(state),
            QueryKind::Stamp(_) => None,
        }
    }

    /// `Destroy`: deletes the GL query object.
    fn destroy(&self, timing: &GpuTimingImpl) {
        timing.gl.delete_query(self.gl_query_id);
    }

    /// `IsAvailable(gpu_timing)`: whether `update_query_results` may run.
    fn is_available(self: &Rc<Self>, timing: &GpuTimingImpl) -> bool {
        match self.kind {
            QueryKind::Elapsed(_) => {
                // The result cannot be read while the last elapsed query has
                // not been ended. Only the last query can be in that state.
                if timing.get_elapsed_query_count() != 0 {
                    let is_last = timing
                        .get_last_elapsed_query()
                        .is_some_and(|last| Rc::as_ptr(&last) == Rc::as_ptr(self));
                    if is_last {
                        return false;
                    }
                }
                timing.gl.query_result_available(self.gl_query_id)
            }
            QueryKind::Stamp(_) => timing.gl.query_result_available(self.gl_query_id),
        }
    }

    /// `UpdateQueryResults(gpu_timing)`: fills in the results. Called after
    /// `is_available` is true.
    fn update_query_results(&self, timing: &GpuTimingImpl) {
        match &self.kind {
            QueryKind::Elapsed(state) => {
                let result_value = timing.gl.query_result_nanoseconds(self.gl_query_id);
                let micro_results = nano_to_micro(result_value);
                // Adjust the previous end time if it is before the current max.
                let first = if state.first_top_level_query.get() {
                    state.query_begin_cpu_time.get()
                } else {
                    0
                };
                let start_time = first
                    .max(state.prev_query_end_time.get())
                    .max(timing.get_max_time_stamp());
                // A result longer than the time since the query began is bad.
                let max_possible_time = timing
                    .get_current_cpu_time()
                    .wrapping_sub(state.query_begin_cpu_time.get());
                if micro_results > max_possible_time {
                    timing.handle_bad_query();
                }
                // Elapsed queries are relative to one another, so they are
                // made relative to the start of the previous one.
                let time_stamp = start_time.wrapping_add(micro_results);
                self.time_stamp.set(time_stamp);
                if let Some(start) = state.query_result_start.borrow().as_ref() {
                    start.set_start_value(start_time);
                }
                if let Some(end) = state.query_result_end.borrow().as_ref() {
                    end.set_end_value(time_stamp);
                }
            }
            QueryKind::Stamp(state) => {
                let result_value = timing.gl.query_result_nanoseconds(self.gl_query_id);
                let micro_results = nano_to_micro(result_value);
                let offset = timing.calculate_timer_offset();
                let adjusted_result = micro_results.wrapping_add(offset);
                if let Some(result) = state.query_result.borrow().as_ref() {
                    result.set_start_value(adjusted_result);
                    result.set_end_value(adjusted_result);
                }
                self.time_stamp.set(adjusted_result);
            }
        }
    }

    /// `PrepareNextUpdate(prev)`: the elapsed query starts after `prev` ends.
    /// Timestamp queries do nothing.
    fn prepare_next_update(&self, prev: &TimerQuery) {
        if let Some(state) = self.elapsed() {
            state.prev_query_end_time.set(prev.time_stamp.get());
        }
    }

    /// `TimeElapsedTimerQuery::StartQuery`: begins the elapsed query, and
    /// returns the result of its start.
    fn start_query(self: &Rc<Self>, timing: &GpuTimingImpl) -> Rc<QueryResult> {
        let state = self.elapsed().expect("start_query is for elapsed queries");
        state
            .query_begin_cpu_time
            .set(timing.get_current_cpu_time());
        if timing.get_elapsed_query_count() == 0 {
            state.first_top_level_query.set(true);
        } else {
            // Stop the current timer query.
            timing.gl.end_time_elapsed_query();
        }
        // Begin a new one-time elapsed query.
        timing.gl.begin_time_elapsed_query(self.gl_query_id);
        let result = Rc::new(QueryResult::default());
        *state.query_result_start.borrow_mut() = Some(Rc::clone(&result));
        // Update the timing state.
        timing.set_last_elapsed_query(Some(Rc::clone(self)));
        timing.inc_elapsed_query_count();
        result
    }

    /// `TimeElapsedTimerQuery::EndQuery`: ends the last elapsed query with
    /// `result` as its end, and continues the timer if others are running.
    fn end_query(self: &Rc<Self>, timing: &GpuTimingImpl, result: Rc<QueryResult>) {
        let last = timing.get_last_elapsed_query();
        if let Some(last) = last.as_ref().and_then(|last| last.elapsed()) {
            *last.query_result_end.borrow_mut() = Some(result);
        }
        timing.dec_elapsed_query_count();
        if timing.get_elapsed_query_count() != 0 {
            // Continue the timer while other queries are still ongoing.
            timing.gl.end_time_elapsed_query();
            timing.gl.begin_time_elapsed_query(self.gl_query_id);
            timing.set_last_elapsed_query(Some(Rc::clone(self)));
        } else {
            // End the query and reset the current offset.
            timing.gl.end_time_elapsed_query();
            timing.set_last_elapsed_query(None);
        }
    }

    /// `TimeStampTimerQuery::DoQuery`: records the timestamp, and returns its
    /// result.
    fn do_query(&self, timing: &GpuTimingImpl) -> Rc<QueryResult> {
        timing.gl.query_counter_timestamp(self.gl_query_id);
        let result = Rc::new(QueryResult::default());
        if let QueryKind::Stamp(state) = &self.kind {
            *state.query_result.borrow_mut() = Some(Rc::clone(&result));
        }
        result
    }
}

/// `GPUTimingImpl`: the GPU timing state of a context. Its timer queries are
/// read in the order they were made.
pub struct GpuTimingImpl {
    gl: Rc<dyn GpuTimingGl>,
    clock: Rc<dyn Clock>,
    cpu_time_for_testing: RefCell<Option<Rc<dyn Fn() -> i64>>>,
    timer_type: TimerType,
    disjoint_counter: Cell<u32>,
    offset: Cell<i64>,
    offset_valid: Cell<bool>,
    force_time_elapsed_query: Cell<bool>,
    timestamp_bit_count_gl: Cell<i32>,
    next_timer_query_id: Cell<u32>,
    next_good_timer_query_id: Cell<u32>,
    query_disjoint_count: Cell<u32>,
    max_time_stamp: Cell<i64>,
    elapsed_query_count: Cell<u32>,
    last_elapsed_query: RefCell<Option<Rc<TimerQuery>>>,
    queries: RefCell<VecDeque<Rc<TimerQuery>>>,
}

/// `GPUTiming::CreateGPUTiming`: the timing state of a context. `has_disjoint`
/// is whether the context has `GL_EXT_disjoint_timer_query`, and
/// `is_at_least_gles_3_0` is whether it is OpenGL ES 3.0 or later.
pub fn create_gpu_timing(
    gl: Rc<dyn GpuTimingGl>,
    clock: Rc<dyn Clock>,
    has_disjoint: bool,
    is_at_least_gles_3_0: bool,
) -> Rc<GpuTimingImpl> {
    let timer_type = if has_disjoint {
        TimerType::Disjoint
    } else {
        TimerType::Invalid
    };
    // The command glGetInteger64v is only supported under ES3 and GL3.2. It is
    // only used for timestamps, so the timestamps are emulated with elapsed
    // queries, and WebGL 1.0 keeps the extension.
    let (force, bits) = if is_at_least_gles_3_0 {
        (false, -1)
    } else {
        (true, 0)
    };
    Rc::new(GpuTimingImpl {
        gl,
        clock,
        cpu_time_for_testing: RefCell::new(None),
        timer_type,
        disjoint_counter: Cell::new(0),
        offset: Cell::new(0),
        offset_valid: Cell::new(false),
        force_time_elapsed_query: Cell::new(force),
        timestamp_bit_count_gl: Cell::new(bits),
        next_timer_query_id: Cell::new(0),
        next_good_timer_query_id: Cell::new(0),
        query_disjoint_count: Cell::new(0),
        max_time_stamp: Cell::new(0),
        elapsed_query_count: Cell::new(0),
        last_elapsed_query: RefCell::new(None),
        queries: RefCell::new(VecDeque::new()),
    })
}

impl GpuTimingImpl {
    /// `ForceTimeElapsedQuery`.
    pub fn force_time_elapsed_query(&self) {
        self.force_time_elapsed_query.set(true);
    }

    /// `IsForceTimeElapsedQuery`.
    pub fn is_force_time_elapsed_query(&self) -> bool {
        self.force_time_elapsed_query.get()
    }

    /// `GetTimerType`.
    pub fn get_timer_type(&self) -> TimerType {
        self.timer_type
    }

    /// `GetDisjointCount`: the number of disjoints so far. A disjoint makes the
    /// offset of the timers invalid.
    pub fn get_disjoint_count(&self) -> u32 {
        if self.timer_type == TimerType::Disjoint && self.gl.gpu_disjoint() != 0 {
            self.offset_valid.set(false);
            self.disjoint_counter
                .set(self.disjoint_counter.get().wrapping_add(1));
        }
        self.disjoint_counter.get()
    }

    /// `GetCurrentCPUTime`: the CPU time in microseconds, or the value of the
    /// test callback.
    pub fn get_current_cpu_time(&self) -> i64 {
        let test_clock = self.cpu_time_for_testing.borrow().clone();
        match test_clock {
            Some(cpu_time) => cpu_time(),
            None => self.clock.now_ticks().since_origin().in_micros(),
        }
    }

    /// `SetCpuTimeForTesting`.
    pub fn set_cpu_time_for_testing(&self, cpu_time: Rc<dyn Fn() -> i64>) {
        *self.cpu_time_for_testing.borrow_mut() = Some(cpu_time);
    }

    /// `CalculateTimerOffset`: the offset from the GPU clock to the CPU clock.
    pub fn calculate_timer_offset(&self) -> i64 {
        if !self.offset_valid.get() {
            if self.timer_type == TimerType::Disjoint {
                let gl_now = self.gl.gpu_timestamp_nanoseconds();
                let cpu_time = self.get_current_cpu_time();
                let micro_offset = cpu_time.wrapping_sub(nano_to_micro(gl_now as u64));
                // The instructions are not accurate to a microsecond, so a
                // difference below one millisecond is discarded.
                let delta = micro_offset.wrapping_sub(self.offset.get());
                if delta.unsigned_abs() / 1000 >= 1 {
                    self.offset.set(micro_offset);
                    self.offset_valid.set(false);
                }
            } else {
                self.offset.set(0);
                self.offset_valid.set(true);
            }
        }
        self.offset.get()
    }

    /// `GetMaxTimeStamp`.
    pub fn get_max_time_stamp(&self) -> i64 {
        self.max_time_stamp.get()
    }

    /// `UpdateMaxTimeStamp`: keeps the largest timestamp.
    fn update_max_time_stamp(&self, value: i64) {
        self.max_time_stamp
            .set(self.max_time_stamp.get().max(value));
    }

    /// `GetElapsedQueryCount`.
    pub fn get_elapsed_query_count(&self) -> u32 {
        self.elapsed_query_count.get()
    }

    /// `IncElapsedQueryCount`.
    pub fn inc_elapsed_query_count(&self) {
        self.elapsed_query_count
            .set(self.elapsed_query_count.get().wrapping_add(1));
    }

    /// `DecElapsedQueryCount`.
    pub fn dec_elapsed_query_count(&self) {
        self.elapsed_query_count
            .set(self.elapsed_query_count.get().wrapping_sub(1));
    }

    /// `SetLastElapsedQuery`.
    fn set_last_elapsed_query(&self, query: Option<Rc<TimerQuery>>) {
        *self.last_elapsed_query.borrow_mut() = query;
    }

    /// `GetLastElapsedQuery`.
    fn get_last_elapsed_query(&self) -> Option<Rc<TimerQuery>> {
        self.last_elapsed_query.borrow().clone()
    }

    /// `HandleBadQuery`: marks every query so far as bad, and signals a
    /// disjoint.
    fn handle_bad_query(&self) {
        self.next_good_timer_query_id
            .set(self.next_timer_query_id.get());
        self.offset_valid.set(false);
        let count = self.disjoint_counter.get().wrapping_add(1);
        self.disjoint_counter.set(count);
        self.query_disjoint_count.set(count);
    }

    /// `IsGoodQueryID`.
    fn is_good_query_id(&self, query_id: u32) -> bool {
        query_id >= self.next_good_timer_query_id.get()
    }

    /// A new query with the next id, in the queue.
    fn push_query(&self, kind: QueryKind) -> Rc<TimerQuery> {
        let id = self.next_timer_query_id.get();
        self.next_timer_query_id.set(id.wrapping_add(1));
        let query = Rc::new(TimerQuery::new(self, id, kind));
        self.queries.borrow_mut().push_back(Rc::clone(&query));
        query
    }

    /// `BeginElapsedTimeQuery`: starts an elapsed query, and returns its
    /// result.
    pub fn begin_elapsed_time_query(&self) -> Rc<QueryResult> {
        let query = self.push_query(QueryKind::Elapsed(ElapsedQueryState::default()));
        query.start_query(self)
    }

    /// `EndElapsedTimeQuery`: ends the elapsed query with `result`.
    pub fn end_elapsed_time_query(&self, result: Rc<QueryResult>) {
        if self.get_elapsed_query_count() > 1 {
            // Another query is still running, so this one is made to end it.
            let query = self.push_query(QueryKind::Elapsed(ElapsedQueryState::default()));
            query.end_query(self, result);
        } else if let Some(last) = self.get_last_elapsed_query() {
            last.end_query(self, result);
        }
    }

    /// `DoTimeStampQuery`: records a timestamp, and returns its result. Where
    /// the driver has no timestamps, an elapsed query gives the same result.
    pub fn do_time_stamp_query(&self) -> Rc<QueryResult> {
        // Some drivers report 0 timestamp bits, which means no timestamps.
        if self.timestamp_bit_count_gl.get() == -1 {
            let bits = self.gl.query_timestamp_bits();
            self.timestamp_bit_count_gl.set(bits);
            if bits == 0 {
                self.force_time_elapsed_query.set(true);
            }
        }
        if self.force_time_elapsed_query.get() {
            let result = self.begin_elapsed_time_query();
            self.end_elapsed_time_query(Rc::clone(&result));
            return result;
        }
        let query = self.push_query(QueryKind::Stamp(StampQueryState::default()));
        query.do_query(self)
    }

    /// `UpdateQueryResults`: reads the queries that are available, in order.
    pub fn update_query_results(&self) {
        // Count the queries that are available, up to the first one that is not.
        let snapshot: Vec<Rc<TimerQuery>> = self.queries.borrow().iter().cloned().collect();
        let mut available_queries = 0;
        for query in &snapshot {
            if !query.is_available(self) {
                break;
            }
            available_queries += 1;
        }

        // Check for disjoints after the availability, as in C++.
        let disjoint_counter = self.get_disjoint_count();
        if disjoint_counter != self.query_disjoint_count.get() {
            self.next_good_timer_query_id
                .set(self.next_timer_query_id.get());
            self.query_disjoint_count.set(disjoint_counter);
        }

        // The results are filled in even after a disjoint. The clients detect
        // the bad data, and the maximum timestamp only takes good queries.
        for _ in 0..available_queries {
            let front = self.queries.borrow().front().cloned();
            let Some(query) = front else {
                break;
            };
            query.update_query_results(self);
            if self.is_good_query_id(query.timer_query_id) {
                self.update_max_time_stamp(query.time_stamp());
            }
            query.destroy(self);
            self.queries.borrow_mut().pop_front();
            let next = self.queries.borrow().front().cloned();
            if let Some(next) = next {
                next.prepare_next_update(&query);
            }
        }
    }

    /// `CreateGPUTimingClient`: a client of this timing state.
    pub fn create_gpu_timing_client(self: &Rc<Self>) -> Rc<GpuTimingClient> {
        Rc::new(GpuTimingClient::new(Some(Rc::clone(self))))
    }
}

/// `GPUTimingClient`: the client that makes the timers of a context.
pub struct GpuTimingClient {
    gpu_timing: Option<Rc<GpuTimingImpl>>,
    timer_type: TimerType,
    disjoint_counter: Cell<u32>,
}

impl GpuTimingClient {
    /// `GPUTimingClient(GPUTimingImpl*)`. A `None` timing is a client with no
    /// timer type.
    pub fn new(gpu_timing: Option<Rc<GpuTimingImpl>>) -> Self {
        let (timer_type, disjoint_counter) = match &gpu_timing {
            Some(timing) => (timing.get_timer_type(), timing.get_disjoint_count()),
            None => (TimerType::Invalid, 0),
        };
        Self {
            gpu_timing,
            timer_type,
            disjoint_counter: Cell::new(disjoint_counter),
        }
    }

    /// `CreateGPUTimer`: a timer of this client. `prefer_elapsed_time` is
    /// also set when the timing state forces elapsed queries.
    pub fn create_gpu_timer(self: &Rc<Self>, prefer_elapsed_time: bool) -> GpuTimer {
        let prefer = prefer_elapsed_time
            || self
                .gpu_timing
                .as_ref()
                .is_some_and(|timing| timing.is_force_time_elapsed_query());
        GpuTimer::new(Rc::clone(self), prefer)
    }

    /// `IsAvailable`: whether the client has a timer type.
    pub fn is_available(&self) -> bool {
        self.timer_type != TimerType::Invalid
    }

    /// `GetTimerTypeName`.
    pub fn get_timer_type_name(&self) -> &'static str {
        match self.timer_type {
            TimerType::Disjoint => "GL_EXT_disjoint_timer_query",
            TimerType::Invalid => "Unknown",
        }
    }

    /// `CheckAndResetTimerErrors`: true when a disjoint happened since the last
    /// check. All earlier timers should then be discarded.
    pub fn check_and_reset_timer_errors(&self) -> bool {
        if self.timer_type != TimerType::Disjoint {
            return false;
        }
        let Some(timing) = &self.gpu_timing else {
            return false;
        };
        let total = timing.get_disjoint_count();
        let triggered = total != self.disjoint_counter.get();
        self.disjoint_counter.set(total);
        triggered
    }

    /// `GetCurrentCPUTime`: zero without a timing state.
    pub fn get_current_cpu_time(&self) -> i64 {
        self.gpu_timing
            .as_ref()
            .map_or(0, |timing| timing.get_current_cpu_time())
    }

    /// `SetCpuTimeForTesting`: does nothing without a timing state.
    pub fn set_cpu_time_for_testing(&self, cpu_time: Rc<dyn Fn() -> i64>) {
        if let Some(timing) = &self.gpu_timing {
            timing.set_cpu_time_for_testing(cpu_time);
        }
    }

    /// `IsForceTimeElapsedQuery`: false without a timing state.
    pub fn is_force_time_elapsed_query(&self) -> bool {
        self.gpu_timing
            .as_ref()
            .is_some_and(|timing| timing.is_force_time_elapsed_query())
    }

    /// `ForceTimeElapsedQuery`: does nothing without a timing state.
    pub fn force_time_elapsed_query(&self) {
        if let Some(timing) = &self.gpu_timing {
            timing.force_time_elapsed_query();
        }
    }
}

/// The state of a `GPUTimer`, `TimerState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TimerState {
    Ready,
    WaitingForEnd,
    WaitingForResult,
    ResultAvailable,
}

/// `GPUTimer`: one timer, which measures a timestamp or an interval.
pub struct GpuTimer {
    use_elapsed_timer: bool,
    timer_state: Cell<TimerState>,
    gpu_timing_client: Rc<GpuTimingClient>,
    time_stamp_result: RefCell<Option<Rc<QueryResult>>>,
    elapsed_timer_result: RefCell<Option<Rc<QueryResult>>>,
}

impl GpuTimer {
    fn new(gpu_timing_client: Rc<GpuTimingClient>, use_elapsed_timer: bool) -> Self {
        Self {
            use_elapsed_timer,
            timer_state: Cell::new(TimerState::Ready),
            gpu_timing_client,
            time_stamp_result: RefCell::new(None),
            elapsed_timer_result: RefCell::new(None),
        }
    }

    /// `Destroy(have_context)`: ends a running elapsed query, when the context
    /// is still there. It must be called before the timer is dropped.
    pub fn destroy(&mut self, have_context: bool) {
        if have_context && self.timer_state.get() == TimerState::WaitingForEnd {
            let result = self.elapsed_timer_result.borrow().clone();
            if let (Some(timing), Some(result)) = (&self.gpu_timing_client.gpu_timing, result) {
                timing.end_elapsed_time_query(result);
            }
        }
    }

    /// `Reset`: forgets the results, and returns the timer to ready.
    pub fn reset(&self) {
        *self.time_stamp_result.borrow_mut() = None;
        *self.elapsed_timer_result.borrow_mut() = None;
        self.timer_state.set(TimerState::Ready);
    }

    /// `QueryTimeStamp`: records a timestamp.
    pub fn query_time_stamp(&self) {
        let Some(timing) = self.gpu_timing_client.gpu_timing.clone() else {
            return;
        };
        self.reset();
        *self.time_stamp_result.borrow_mut() = Some(timing.do_time_stamp_query());
        self.timer_state.set(TimerState::WaitingForResult);
    }

    /// `Start`: begins a measured interval. A timestamp is also taken, unless
    /// only elapsed time is used.
    pub fn start(&self) {
        let Some(timing) = self.gpu_timing_client.gpu_timing.clone() else {
            return;
        };
        self.reset();
        if !self.use_elapsed_timer {
            *self.time_stamp_result.borrow_mut() = Some(timing.do_time_stamp_query());
        }
        *self.elapsed_timer_result.borrow_mut() = Some(timing.begin_elapsed_time_query());
        self.timer_state.set(TimerState::WaitingForEnd);
    }

    /// `End`: ends the interval that `start` began.
    pub fn end(&self) {
        let Some(timing) = self.gpu_timing_client.gpu_timing.clone() else {
            return;
        };
        let result = self.elapsed_timer_result.borrow().clone();
        if let Some(result) = result {
            timing.end_elapsed_time_query(result);
        }
        self.timer_state.set(TimerState::WaitingForResult);
    }

    /// `IsAvailable`: whether the results are read. It may read them now.
    pub fn is_available(&self) -> bool {
        if self.timer_state.get() == TimerState::WaitingForResult {
            // Elapsed timers are only used after the timestamp query, so the
            // elapsed result is read when there is one.
            let result = self
                .elapsed_timer_result
                .borrow()
                .clone()
                .or_else(|| self.time_stamp_result.borrow().clone());
            if let Some(result) = result {
                if result.is_available() {
                    self.timer_state.set(TimerState::ResultAvailable);
                } else if let Some(timing) = self.gpu_timing_client.gpu_timing.clone() {
                    timing.update_query_results();
                    if result.is_available() {
                        self.timer_state.set(TimerState::ResultAvailable);
                    }
                }
            }
        }
        self.timer_state.get() == TimerState::ResultAvailable
    }

    /// `GetStartEndTimestamps`: the start and end of the measurement. Zeros when
    /// there is no result.
    pub fn get_start_end_timestamps(&self) -> (i64, i64) {
        let time_stamp = self.time_stamp_result.borrow().clone();
        let elapsed = self.elapsed_timer_result.borrow().clone();
        let start = match (&time_stamp, &elapsed) {
            (Some(stamp), _) => stamp.get_start_value(),
            (None, Some(elapsed)) => elapsed.get_start_value(),
            (None, None) => 0,
        };
        let elapsed_time = elapsed.as_ref().map_or(0, |elapsed| elapsed.get_delta());
        (start, start.wrapping_add(elapsed_time))
    }

    /// `GetDeltaElapsed`: the elapsed time, or zero without an elapsed query.
    pub fn get_delta_elapsed(&self) -> i64 {
        self.elapsed_timer_result
            .borrow()
            .as_ref()
            .map_or(0, |elapsed| elapsed.get_delta())
    }

    /// Whether this timer uses only elapsed time, as the constructor was given.
    pub fn uses_elapsed_timer(&self) -> bool {
        self.use_elapsed_timer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{Clock, TestClock, TimeDelta};

    /// A fake GL with a GPU clock that the test sets. Each query is available
    /// once `finish_queries` runs.
    #[derive(Default)]
    struct FakeGl {
        next_id: Cell<u32>,
        bits: i32,
        disjoint: Cell<i32>,
        gpu_now: Cell<i64>,
        results: RefCell<Vec<(u32, u64)>>,
        pending: RefCell<Vec<u32>>,
        available: RefCell<Vec<u32>>,
        began: RefCell<Vec<u32>>,
        ended: Cell<u32>,
        stamped: RefCell<Vec<u32>>,
        /// When set, the GPU clock is the CPU clock, so the offset is zero.
        clock: Option<Rc<TestClock>>,
    }

    impl GpuTimingGl for FakeGl {
        fn gen_query(&self) -> u32 {
            let id = self.next_id.get() + 1;
            self.next_id.set(id);
            id
        }
        fn delete_query(&self, id: u32) {
            self.pending.borrow_mut().retain(|&q| q != id);
            self.available.borrow_mut().retain(|&q| q != id);
        }
        fn begin_time_elapsed_query(&self, id: u32) {
            self.began.borrow_mut().push(id);
            self.pending.borrow_mut().push(id);
        }
        fn end_time_elapsed_query(&self) {
            self.ended.set(self.ended.get() + 1);
        }
        fn query_counter_timestamp(&self, id: u32) {
            self.stamped.borrow_mut().push(id);
            self.pending.borrow_mut().push(id);
        }
        fn query_result_available(&self, id: u32) -> bool {
            self.available.borrow().contains(&id)
        }
        fn query_result_nanoseconds(&self, id: u32) -> u64 {
            self.results
                .borrow()
                .iter()
                .find(|(q, _)| *q == id)
                .map_or(0, |(_, ns)| *ns)
        }
        fn query_timestamp_bits(&self) -> i32 {
            self.bits
        }
        fn gpu_disjoint(&self) -> i32 {
            self.disjoint.get()
        }
        fn gpu_timestamp_nanoseconds(&self) -> i64 {
            match &self.clock {
                Some(clock) => clock.now_ticks().since_origin().in_micros() * 1000,
                None => self.gpu_now.get(),
            }
        }
    }

    fn timing_with(gl: Rc<FakeGl>, clock: Rc<TestClock>, gles3: bool) -> Rc<GpuTimingImpl> {
        create_gpu_timing(gl, clock, true, gles3)
    }

    #[test]
    fn nanoseconds_round_to_microseconds() {
        assert_eq!(0, nano_to_micro(499));
        assert_eq!(1, nano_to_micro(500));
        assert_eq!(2, nano_to_micro(2_499));
        assert_eq!(3, nano_to_micro(2_500));
    }

    #[test]
    fn query_result_delta_and_availability() {
        let result = QueryResult::default();
        assert!(!result.is_available());
        result.set_start_value(10);
        result.set_end_value(25);
        assert!(result.is_available());
        assert_eq!(15, result.get_delta());
        assert_eq!((10, 25), (result.get_start_value(), result.get_end_value()));
    }

    #[test]
    fn disjoint_timer_type_name_and_availability() {
        let gl = Rc::new(FakeGl::default());
        let clock = Rc::new(TestClock::default());
        let timing = timing_with(gl, clock, true);
        let client = timing.create_gpu_timing_client();
        assert!(client.is_available());
        assert_eq!("GL_EXT_disjoint_timer_query", client.get_timer_type_name());
        let none = GpuTimingClient::new(None);
        assert!(!none.is_available());
        assert_eq!("Unknown", none.get_timer_type_name());
    }

    #[test]
    fn gles2_forces_elapsed_queries_for_timestamps() {
        let gl = Rc::new(FakeGl::default());
        let clock = Rc::new(TestClock::default());
        let timing = timing_with(Rc::clone(&gl), clock, false);
        assert!(timing.is_force_time_elapsed_query());
        let _ = timing.do_time_stamp_query();
        // No counter query was made: the timestamp is an elapsed query.
        assert!(gl.stamped.borrow().is_empty());
        assert_eq!(1, gl.began.borrow().len());
    }

    #[test]
    fn no_timestamp_bits_forces_elapsed_queries() {
        let gl = Rc::new(FakeGl {
            bits: 0,
            ..FakeGl::default()
        });
        let clock = Rc::new(TestClock::default());
        let timing = timing_with(Rc::clone(&gl), clock, true);
        assert!(!timing.is_force_time_elapsed_query());
        let _ = timing.do_time_stamp_query();
        assert!(timing.is_force_time_elapsed_query());
        assert!(gl.stamped.borrow().is_empty());
    }

    #[test]
    fn timestamp_query_is_read_after_it_is_available() {
        let clock = Rc::new(TestClock::default());
        let gl = Rc::new(FakeGl {
            bits: 64,
            clock: Some(Rc::clone(&clock)),
            ..FakeGl::default()
        });
        let timing = timing_with(Rc::clone(&gl), Rc::clone(&clock), true);
        let result = timing.do_time_stamp_query();
        assert!(!result.is_available());
        assert_eq!(vec![1], *gl.stamped.borrow());
        // The GPU clock equals the CPU clock, so there is no offset.
        gl.results.borrow_mut().push((1, 5_000));
        gl.available.borrow_mut().push(1);
        timing.update_query_results();
        assert!(result.is_available());
        assert_eq!(5, result.get_start_value());
        assert_eq!(5, result.get_end_value());
    }

    #[test]
    fn bad_elapsed_result_signals_a_disjoint() {
        let gl = Rc::new(FakeGl::default());
        let clock = Rc::new(TestClock::default());
        let timing = timing_with(Rc::clone(&gl), clock, true);
        let client = GpuTimingClient::new(Some(Rc::clone(&timing)));
        let timer_result = timing.begin_elapsed_time_query();
        timing.end_elapsed_time_query(Rc::clone(&timer_result));
        // A result longer than the time since the query began is bad.
        gl.results.borrow_mut().push((1, 1_000_000_000));
        gl.available.borrow_mut().push(1);
        timing.update_query_results();
        assert!(timer_result.is_available());
        assert!(client.check_and_reset_timer_errors());
        assert!(!client.check_and_reset_timer_errors());
    }

    #[test]
    fn timer_measures_a_start_and_end() {
        let clock = Rc::new(TestClock::default());
        let gl = Rc::new(FakeGl {
            bits: 64,
            clock: Some(Rc::clone(&clock)),
            ..FakeGl::default()
        });
        let timing = timing_with(Rc::clone(&gl), Rc::clone(&clock), true);
        let client = Rc::new(GpuTimingClient::new(Some(timing)));
        let timer = client.create_gpu_timer(false);
        timer.start();
        timer.end();
        // The CPU time passes while the timer runs: 100 microseconds.
        clock.advance(TimeDelta::from_micros(100));
        assert!(!timer.is_available());
        // Both queries of the timer are read, in order.
        gl.results.borrow_mut().extend([(1, 0), (2, 3_000)]);
        gl.available.borrow_mut().extend([1, 2]);
        assert!(timer.is_available());
        // The timestamp is the GPU result of 0, with no offset. The elapsed
        // time is the 3 microseconds of its GPU result.
        assert_eq!((0, 3), timer.get_start_end_timestamps());
        assert_eq!(3, timer.get_delta_elapsed());
    }
}
