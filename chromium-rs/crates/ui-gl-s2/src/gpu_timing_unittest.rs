// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gpu_timing_unittest.cc`, with the GL calls of `GPUTimingFake` as a
//! fake [`GpuTimingGl`]. The C++ `GPUTimingClient` is the [`GpuTimingImpl`] of
//! one context, and `GPUTimer` is the [`QueryResult`] that a timestamp query
//! returns.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::time::TestClock;
use ui_gl_s1::gpu_timing::{create_gpu_timing, GpuTimingGl, GpuTimingImpl, QueryResult};

/// The C++ `base::Time::kNanosecondsPerMicrosecond`.
const NANOSECONDS_PER_MICROSECOND: i64 = 1000;

/// What a query recorded, as `GPUTimingFake::QueryResult` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FakeResult {
    TimeStamp { value: i64 },
    Elapsed { begin: i64, value: i64 },
}

/// The fake GL of `GPUTimingFake`: the GL time moves with the fake CPU time,
/// and the queries record the time when they run.
struct FakeGl {
    fake_cpu_time: Rc<Cell<i64>>,
    current_gl_time: Cell<i64>,
    gl_cpu_time_offset: Cell<i64>,
    timestamp_bits: Cell<i32>,
    next_query_id: Cell<u32>,
    allocated_queries: RefCell<BTreeSet<u32>>,
    query_results: RefCell<BTreeMap<u32, FakeResult>>,
    current_elapsed: RefCell<Option<(u32, i64)>>,
    disjointed: Cell<bool>,
}

impl FakeGl {
    fn new(fake_cpu_time: Rc<Cell<i64>>) -> Self {
        Self {
            fake_cpu_time,
            current_gl_time: Cell::new(0),
            gl_cpu_time_offset: Cell::new(0),
            timestamp_bits: Cell::new(64),
            next_query_id: Cell::new(23),
            allocated_queries: RefCell::new(BTreeSet::new()),
            query_results: RefCell::new(BTreeMap::new()),
            current_elapsed: RefCell::new(None),
            disjointed: Cell::new(false),
        }
    }

    /// `SetCPUGLOffset`.
    fn set_cpu_gl_offset(&self, offset: i64) {
        self.gl_cpu_time_offset.set(offset);
    }

    /// `SetCurrentCPUTime`: the CPU time moves, and the GL time moves with it.
    fn set_current_cpu_time(&self, current_time: i64) {
        self.fake_cpu_time.set(current_time);
        self.current_gl_time
            .set((current_time + self.gl_cpu_time_offset.get()) * NANOSECONDS_PER_MICROSECOND);
    }
}

impl GpuTimingGl for FakeGl {
    fn gen_query(&self) -> u32 {
        let id = self.next_query_id.get();
        self.next_query_id.set(id + 1);
        self.allocated_queries.borrow_mut().insert(id);
        id
    }

    fn delete_query(&self, id: u32) {
        self.allocated_queries.borrow_mut().remove(&id);
        self.query_results.borrow_mut().remove(&id);
        let mut elapsed = self.current_elapsed.borrow_mut();
        if elapsed.is_some_and(|(query_id, _)| query_id == id) {
            *elapsed = None;
        }
    }

    fn begin_time_elapsed_query(&self, id: u32) {
        let mut elapsed = self.current_elapsed.borrow_mut();
        assert!(elapsed.is_none(), "an elapsed query is already active");
        *elapsed = Some((id, self.current_gl_time.get()));
    }

    fn end_time_elapsed_query(&self) {
        let Some((id, begin)) = self.current_elapsed.borrow_mut().take() else {
            panic!("no elapsed query is active");
        };
        self.query_results.borrow_mut().insert(
            id,
            FakeResult::Elapsed {
                begin,
                value: self.current_gl_time.get(),
            },
        );
    }

    fn query_counter_timestamp(&self, id: u32) {
        assert!(
            self.allocated_queries.borrow().contains(&id),
            "the timestamp query is not allocated"
        );
        self.query_results.borrow_mut().insert(
            id,
            FakeResult::TimeStamp {
                value: self.current_gl_time.get(),
            },
        );
    }

    fn query_result_available(&self, id: u32) -> bool {
        match self.query_results.borrow().get(&id) {
            Some(FakeResult::TimeStamp { value }) | Some(FakeResult::Elapsed { value, .. }) => {
                *value <= self.current_gl_time.get()
            }
            None => false,
        }
    }

    fn query_result_nanoseconds(&self, id: u32) -> u64 {
        match self.query_results.borrow().get(&id) {
            Some(FakeResult::TimeStamp { value }) => *value as u64,
            Some(FakeResult::Elapsed { begin, value }) => value.wrapping_sub(*begin) as u64,
            None => panic!("the query has no result"),
        }
    }

    fn query_timestamp_bits(&self) -> i32 {
        self.timestamp_bits.get()
    }

    fn gpu_disjoint(&self) -> i32 {
        let disjoint = self.disjointed.get();
        self.disjointed.set(false);
        i32::from(disjoint)
    }

    fn gpu_timestamp_nanoseconds(&self) -> i64 {
        self.current_gl_time.get()
    }
}

/// The fixture of `GPUTimingTest`: one context's timing state on the fake GL.
struct Fixture {
    fake_cpu_time: Rc<Cell<i64>>,
    gl: Rc<FakeGl>,
    timing: Rc<GpuTimingImpl>,
}

impl Fixture {
    /// `SetupGLContext`: an ES 3.0 context with `GL_EXT_disjoint_timer_query`,
    /// and the fake CPU time for the clock of the timing state.
    fn new() -> Self {
        let fake_cpu_time = Rc::new(Cell::new(0));
        let gl = Rc::new(FakeGl::new(Rc::clone(&fake_cpu_time)));
        let timing = create_gpu_timing(
            Rc::clone(&gl) as Rc<dyn GpuTimingGl>,
            Rc::new(TestClock::default()),
            true,
            true,
        );
        let cpu_time = Rc::clone(&fake_cpu_time);
        timing.set_cpu_time_for_testing(Rc::new(move || cpu_time.get()));
        Self {
            fake_cpu_time,
            gl,
            timing,
        }
    }
}

/// `IsAvailable` of a `GPUTimer`: the timing state reads the queries that
/// are ready, and then the result says whether it is available.
fn is_available(timing: &GpuTimingImpl, result: &QueryResult) -> bool {
    timing.update_query_results();
    result.is_available()
}

#[test]
fn fake_timer_test() {
    let fixture = Fixture::new();
    fixture.gl.set_current_cpu_time(123);
    assert_eq!(fixture.timing.get_current_cpu_time(), 123);
    assert_eq!(fixture.fake_cpu_time.get(), 123);
    // The C++ test also sets an empty callback, which goes back to the real
    // clock. This API has no way to clear the callback, so that part is not
    // checked here.
}

#[test]
fn force_time_elapsed_query() {
    // Test that forcing time elapsed query affects all clients.
    let fixture = Fixture::new();
    let client1 = Rc::clone(&fixture.timing);
    assert!(!client1.is_force_time_elapsed_query());
    let client_force = Rc::clone(&fixture.timing);
    assert!(!client1.is_force_time_elapsed_query());
    client_force.force_time_elapsed_query();
    assert!(client1.is_force_time_elapsed_query());
    assert!(client1.is_force_time_elapsed_query());
    let client2 = Rc::clone(&fixture.timing);
    assert!(client2.is_force_time_elapsed_query());
}

#[test]
fn query_time_stamp_test() {
    let fixture = Fixture::new();
    let begin_cpu_time: i64 = 1230;
    let begin_gl_time = 10 * NANOSECONDS_PER_MICROSECOND;
    let cpu_gl_offset = begin_gl_time / NANOSECONDS_PER_MICROSECOND - begin_cpu_time;
    fixture.gl.set_cpu_gl_offset(cpu_gl_offset);
    fixture.gl.set_current_cpu_time(begin_cpu_time);
    let gpu_timer = fixture.timing.do_time_stamp_query();

    fixture.gl.set_current_cpu_time(begin_cpu_time - 1);
    assert!(!is_available(&fixture.timing, &gpu_timer));
    fixture.gl.set_current_cpu_time(begin_cpu_time);
    assert!(is_available(&fixture.timing, &gpu_timer));
    fixture.gl.set_current_cpu_time(begin_cpu_time + 1);
    assert!(is_available(&fixture.timing, &gpu_timer));
    assert_eq!(gpu_timer.get_delta(), 0);
    assert_eq!(gpu_timer.get_start_value(), begin_cpu_time);
    assert_eq!(gpu_timer.get_end_value(), begin_cpu_time);
}

#[test]
fn query_timestamp_using_elapsed_test() {
    // Test timestamp queries on platforms with GL_EXT_disjoint_timer_query but
    // still lack support for timestamp queries
    let fixture = Fixture::new();
    fixture.gl.timestamp_bits.set(0);
    let begin_cpu_time: i64 = 123;
    let begin_gl_time = 10 * NANOSECONDS_PER_MICROSECOND;
    let cpu_gl_offset = begin_gl_time - begin_cpu_time;
    fixture.gl.set_cpu_gl_offset(cpu_gl_offset);
    fixture.gl.set_current_cpu_time(begin_cpu_time);
    let gpu_timer = fixture.timing.do_time_stamp_query();

    fixture.gl.set_current_cpu_time(begin_cpu_time - 1);
    assert!(!is_available(&fixture.timing, &gpu_timer));
    fixture.gl.set_current_cpu_time(begin_cpu_time + 1);
    assert!(is_available(&fixture.timing, &gpu_timer));
    assert_eq!(gpu_timer.get_delta(), 0);
    assert_eq!(gpu_timer.get_start_value(), begin_cpu_time);
    assert_eq!(gpu_timer.get_end_value(), begin_cpu_time);
    // Force time elapsed won't be set until a query is actually attempted
    assert!(fixture.timing.is_force_time_elapsed_query());
}
