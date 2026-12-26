// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes for the query tests. They replace `MockGLInterface`, the GPU timing
//! fake `gl::GPUTimingFake`, `MockGLES2Decoder`, `MockErrorState` and the
//! shared memory of `GpuServiceTest`.
//!
//! The C++ mocks check their `EXPECT_CALL`s when the test ends. Here every GL
//! call of a query is recorded in [`FakeGl::calls`], and a test checks the
//! calls that it expects with [`FakeGl::take_calls`].

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::rc::Rc;

use chromium_base::time::TimeTicks;
use gpu_command_buffer_client_6::gl::{
    GL_ANY_SAMPLES_PASSED, GL_TIMESTAMP_EXT, GL_TIME_ELAPSED_EXT,
};
use gpu_command_buffer_s1::buffer::Buffer;
use gpu_command_buffer_s3::gl2_types::{GLenum, GLuint};
use ui_gfx_s1::gpu_fence_handle::GpuFenceHandle;
use ui_gl_s1::gpu_timing::GpuTimingGl;
use ui_gl_s3::gl_display_egl_api::EglDisplayApi;
use ui_gl_s3::gl_fence::{GlFence, GlFenceEnvironment};

use crate::query_manager::QueryEnvironment;

/// `GL_QUERY_RESULT_AVAILABLE_EXT`. The value is the GL ES 3.0 value, since the
/// Khronos headers are not in the source tree.
pub const GL_QUERY_RESULT_AVAILABLE_EXT: GLenum = 0x8867;
/// `GL_QUERY_RESULT_EXT`. The value is the GL ES 3.0 value, since the Khronos
/// headers are not in the source tree.
pub const GL_QUERY_RESULT_EXT: GLenum = 0x8866;
/// `GL_ANY_SAMPLES_PASSED_EXT`, the same value as `GL_ANY_SAMPLES_PASSED`.
pub const GL_ANY_SAMPLES_PASSED_EXT: GLenum = GL_ANY_SAMPLES_PASSED;

/// The `GL_TIMESTAMP_EXT` and `GL_TIME_ELAPSED_EXT` targets are the values of
/// the client crate, which were compared with `gl_enums_implementation_autogen.h`.
const _: () = assert!(GL_TIME_ELAPSED_EXT == 0x88BF && GL_TIMESTAMP_EXT == 0x8E28);

/// The result of one GL call of a query, as `GLES2QueryManager` sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GlCall {
    /// `glGenQueries(1, &id)`: the ID that it returned.
    GenQueries(GLuint),
    /// `glDeleteQueries(ids.size(), ids)`.
    DeleteQueries(Vec<GLuint>),
    /// `glBeginQuery(target, id)`.
    BeginQuery { target: GLenum, id: GLuint },
    /// `glEndQuery(target)`.
    EndQuery { target: GLenum },
    /// `glGetQueryObjectuiv(id, pname, ...)`.
    GetQueryObjectuiv { id: GLuint, pname: GLenum },
}

/// What a GPU timer query recorded, as `GPUTimingFake::QueryResult` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TimerResult {
    /// `kQueryResultType_TimeStamp`: the time when the query ran.
    TimeStamp { value: i64 },
    /// `kQueryResultType_Elapsed`: when the query ended, and when it began.
    Elapsed { begin_time: i64, value: i64 },
}

/// The GL of one context, with the state of `GPUTimingFake`: the GL clock moves
/// with the fake CPU clock, and the timer queries record the time when they run.
pub struct FakeGl {
    /// Every GL call of the queries, in order, until [`FakeGl::take_calls`].
    calls: RefCell<Vec<GlCall>>,
    /// The IDs that `glGenQueries` returns first, in order.
    scripted_ids: RefCell<VecDeque<GLuint>>,
    /// The ID that `glGenQueries` returns when no ID is scripted.
    next_generated_id: Cell<GLuint>,
    /// `glGetQueryObjectuiv(id, GL_QUERY_RESULT_AVAILABLE_EXT)`, in order.
    available: RefCell<HashMap<GLuint, VecDeque<GLuint>>>,
    /// `glGetQueryObjectuiv(id, GL_QUERY_RESULT_EXT)`, in order.
    results: RefCell<HashMap<GLuint, VecDeque<GLuint>>>,
    /// `GPUTimingFake::fake_cpu_time_`, shared with the CPU time callback.
    fake_cpu_time: Rc<Cell<i64>>,
    /// `current_gl_time_`, in nanoseconds.
    current_gl_time: Cell<i64>,
    /// `gl_cpu_time_offset_`, in microseconds.
    gl_cpu_time_offset: Cell<i64>,
    /// `next_query_id_` of the timer queries.
    next_timer_query_id: Cell<u32>,
    /// `allocated_queries_` of the timer queries.
    allocated_timer_queries: RefCell<BTreeSet<u32>>,
    /// `query_results_` of the timer queries.
    timer_results: RefCell<BTreeMap<u32, TimerResult>>,
    /// `current_elapsed_query_`: the active elapsed query, and its begin time.
    current_elapsed: RefCell<Option<(u32, i64)>>,
    /// `disjointed_`: set by [`FakeGl::set_disjoint`], read and cleared by the
    /// `GL_GPU_DISJOINT_EXT` query.
    disjointed: Cell<bool>,
}

impl FakeGl {
    /// A GL whose CPU clock is `fake_cpu_time`.
    pub fn new(fake_cpu_time: Rc<Cell<i64>>) -> Self {
        Self {
            calls: RefCell::new(Vec::new()),
            scripted_ids: RefCell::new(VecDeque::new()),
            next_generated_id: Cell::new(1),
            available: RefCell::new(HashMap::new()),
            results: RefCell::new(HashMap::new()),
            fake_cpu_time,
            current_gl_time: Cell::new(0),
            gl_cpu_time_offset: Cell::new(0),
            next_timer_query_id: Cell::new(23),
            allocated_timer_queries: RefCell::new(BTreeSet::new()),
            timer_results: RefCell::new(BTreeMap::new()),
            current_elapsed: RefCell::new(None),
            disjointed: Cell::new(false),
        }
    }

    /// The GL calls of the queries since the last call of this method.
    pub fn take_calls(&self) -> Vec<GlCall> {
        std::mem::take(&mut *self.calls.borrow_mut())
    }

    /// `glGenQueries(1, &id)`: returns the next scripted ID, or a new one.
    pub fn gen_query(&self) -> GLuint {
        let id = self
            .scripted_ids
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| {
                let id = self.next_generated_id.get();
                self.next_generated_id.set(id + 1);
                id
            });
        self.calls.borrow_mut().push(GlCall::GenQueries(id));
        id
    }

    /// `glDeleteQueries(ids.len(), ids)`.
    pub fn delete_queries(&self, ids: &[GLuint]) {
        self.calls
            .borrow_mut()
            .push(GlCall::DeleteQueries(ids.to_vec()));
    }

    /// `glGetQueryObjectuiv(id, pname)`: the next scripted value. A query that
    /// has no scripted value has no result, which is 0.
    pub fn get_query_object_uiv(&self, id: GLuint, pname: GLenum) -> GLuint {
        self.calls
            .borrow_mut()
            .push(GlCall::GetQueryObjectuiv { id, pname });
        let script = if pname == GL_QUERY_RESULT_AVAILABLE_EXT {
            &self.available
        } else {
            &self.results
        };
        script
            .borrow_mut()
            .get_mut(&id)
            .and_then(VecDeque::pop_front)
            .unwrap_or(0)
    }

    /// The next value of `glGetQueryObjectuiv(id, GL_QUERY_RESULT_AVAILABLE_EXT)`.
    pub fn script_available(&self, id: GLuint, values: &[GLuint]) {
        self.available
            .borrow_mut()
            .entry(id)
            .or_default()
            .extend(values.iter().copied());
    }

    /// The next value of `glGetQueryObjectuiv(id, GL_QUERY_RESULT_EXT)`.
    pub fn script_result(&self, id: GLuint, values: &[GLuint]) {
        self.results
            .borrow_mut()
            .entry(id)
            .or_default()
            .extend(values.iter().copied());
    }

    /// The next ID that `glGenQueries` returns.
    pub fn script_gen_query(&self, id: GLuint) {
        self.scripted_ids.borrow_mut().push_back(id);
    }

    /// `SetCurrentGLTime`: the GL time, in nanoseconds. The fake CPU time follows.
    pub fn set_current_gl_time(&self, nanoseconds: i64) {
        self.current_gl_time.set(nanoseconds);
        self.fake_cpu_time
            .set(nanoseconds / NANOSECONDS_PER_MICROSECOND - self.gl_cpu_time_offset.get());
    }

    /// `SetDisjoint()`: the next `GL_GPU_DISJOINT_EXT` query reports a disjoint.
    pub fn set_disjoint(&self) {
        self.disjointed.set(true);
    }
}

/// `base::Time::kNanosecondsPerMicrosecond`.
pub const NANOSECONDS_PER_MICROSECOND: i64 = 1000;

impl QueryEnvironment for FakeGl {
    fn gl_begin_query(&self, target: GLenum, id: GLuint) {
        self.calls
            .borrow_mut()
            .push(GlCall::BeginQuery { target, id });
    }

    fn gl_end_query(&self, target: GLenum) {
        self.calls.borrow_mut().push(GlCall::EndQuery { target });
    }

    fn now(&self) -> TimeTicks {
        TimeTicks::default()
    }
}

impl GpuTimingGl for FakeGl {
    fn gen_query(&self) -> u32 {
        let id = self.next_timer_query_id.get();
        self.next_timer_query_id.set(id + 1);
        self.allocated_timer_queries.borrow_mut().insert(id);
        id
    }

    fn delete_query(&self, id: u32) {
        self.allocated_timer_queries.borrow_mut().remove(&id);
        self.timer_results.borrow_mut().remove(&id);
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
        let Some((id, begin_time)) = self.current_elapsed.borrow_mut().take() else {
            panic!("no elapsed query is active");
        };
        self.timer_results.borrow_mut().insert(
            id,
            TimerResult::Elapsed {
                begin_time,
                value: self.current_gl_time.get(),
            },
        );
    }

    fn query_counter_timestamp(&self, id: u32) {
        assert!(
            self.allocated_timer_queries.borrow().contains(&id),
            "the timestamp query is not allocated"
        );
        self.timer_results.borrow_mut().insert(
            id,
            TimerResult::TimeStamp {
                value: self.current_gl_time.get(),
            },
        );
    }

    fn query_result_available(&self, id: u32) -> bool {
        match self.timer_results.borrow().get(&id) {
            Some(TimerResult::TimeStamp { value }) | Some(TimerResult::Elapsed { value, .. }) => {
                *value <= self.current_gl_time.get()
            }
            None => false,
        }
    }

    fn query_result_nanoseconds(&self, id: u32) -> u64 {
        match self.timer_results.borrow().get(&id) {
            Some(TimerResult::TimeStamp { value }) => *value as u64,
            Some(TimerResult::Elapsed { begin_time, value }) => {
                value.wrapping_sub(*begin_time) as u64
            }
            None => panic!("the timer query has no result"),
        }
    }

    fn query_timestamp_bits(&self) -> i32 {
        64
    }

    fn gpu_disjoint(&self) -> i32 {
        i32::from(self.disjointed.replace(false))
    }

    fn gpu_timestamp_nanoseconds(&self) -> i64 {
        self.current_gl_time.get()
    }
}

impl GlFenceEnvironment for FakeGl {
    fn gl_version_is_es3(&self) -> bool {
        true
    }

    fn driver_has_nv_fence(&self) -> bool {
        false
    }

    fn display_for_current_context(&self) -> Option<Rc<dyn EglDisplayApi>> {
        None
    }

    fn default_display(&self) -> Option<Rc<dyn EglDisplayApi>> {
        None
    }

    fn new_arb_fence(&self) -> Box<dyn GlFence> {
        panic!("the query tests make no fence")
    }

    fn new_egl_fence(&self) -> Option<Box<dyn GlFence>> {
        None
    }

    fn new_nv_fence(&self) -> Box<dyn GlFence> {
        panic!("the query tests make no fence")
    }

    fn new_native_fence_from_handle(&self, _handle: GpuFenceHandle) -> Box<dyn GlFence> {
        panic!("the query tests make no fence")
    }

    fn new_native_fence_for_gpu_fence(&self) -> Box<dyn GlFence> {
        panic!("the query tests make no fence")
    }
}

/// `MockGLES2Decoder` and its `ErrorState`: the shared memory of the decoder,
/// and the GL errors that `GetGLError()` returns.
pub struct FakeDecoder {
    /// The GL of the decoder's context.
    pub gl: Rc<FakeGl>,
    /// The shared memory buffers, by ID.
    shared_memory: RefCell<HashMap<i32, Rc<Buffer>>>,
    /// `GetGLError()` results, in order. No error is 0 (`GL_NO_ERROR`).
    errors: RefCell<VecDeque<GLenum>>,
}

impl FakeDecoder {
    /// A decoder on `gl`, with no shared memory.
    pub fn new(gl: Rc<FakeGl>) -> Self {
        Self {
            gl,
            shared_memory: RefCell::new(HashMap::new()),
            errors: RefCell::new(VecDeque::new()),
        }
    }

    /// `RegisterSharedMemory`: the buffer that has `id`.
    pub fn register_shared_memory(&self, id: i32, buffer: Rc<Buffer>) {
        self.shared_memory.borrow_mut().insert(id, buffer);
    }

    /// `GetSharedMemoryBuffer(shm_id)`.
    pub fn shared_memory_buffer(&self, id: i32) -> Option<Rc<Buffer>> {
        self.shared_memory.borrow().get(&id).cloned()
    }

    /// `GetSharedMemoryAs<T>(shm_id, offset, size)`: the buffer, if the `size`
    /// bytes at `offset` are in it. The caller reads the bytes it needs.
    pub fn shared_memory_at(&self, id: i32, offset: u32, size: u32) -> Option<Rc<Buffer>> {
        let buffer = self.shared_memory_buffer(id)?;
        buffer.get_data_address(offset, size)?;
        Some(buffer)
    }

    /// The next value of `GetErrorState()->GetGLError()`.
    pub fn script_gl_error(&self, error: GLenum) {
        self.errors.borrow_mut().push_back(error);
    }

    /// `GetErrorState()->GetGLError()`. Without a script it is `GL_NO_ERROR`.
    pub fn get_gl_error(&self) -> GLenum {
        self.errors.borrow_mut().pop_front().unwrap_or(0)
    }
}

/// Reads the `QuerySync` at `offset` in `buffer`: `process_count` and `result`.
pub fn read_query_sync(buffer: &Buffer, offset: u32) -> (i32, u64) {
    let bytes = buffer
        .read_bytes(offset, 12)
        .expect("a QuerySync fits in the buffer");
    let mut process_count = [0u8; 4];
    let mut result = [0u8; 8];
    process_count.copy_from_slice(&bytes[0..4]);
    result.copy_from_slice(&bytes[4..12]);
    (
        i32::from_ne_bytes(process_count),
        u64::from_ne_bytes(result),
    )
}

/// `QuerySync::Reset()`: the process count and the result are zero.
pub fn reset_query_sync(buffer: &Buffer, offset: u32) {
    assert!(buffer.write_bytes(offset, &[0u8; 12]));
}

/// `DisjointValueSync::GetDisjointCount()`.
pub fn read_disjoint_count(buffer: &Buffer, offset: u32) -> u32 {
    let bytes = buffer
        .read_bytes(offset, 4)
        .expect("a DisjointValueSync fits in the buffer");
    let mut count = [0u8; 4];
    count.copy_from_slice(&bytes[0..4]);
    u32::from_ne_bytes(count)
}

/// `DisjointValueSync::Reset()` and `SetDisjointCount(count)`: writes `count`.
pub fn write_disjoint_count(buffer: &Buffer, offset: u32, count: u32) {
    assert!(buffer.write_bytes(offset, &count.to_ne_bytes()));
}
