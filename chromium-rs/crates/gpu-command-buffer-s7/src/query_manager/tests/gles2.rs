// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `gpu/command_buffer/service/gles2_query_manager.cc` that the
//! query tests use: `BooleanQuery`, `SummedIntegerQuery`, `GetErrorQuery`,
//! `TimeElapsedQuery`, `TimeStampQuery` and `GLES2QueryManager`. The C++
//! subclasses of `QueryManager::Query` are [`QueryKind`]s here.
//!
//! Not ported here: `AsyncReadPixelsCompletedQuery`, which waits for the
//! decoder's `WaitForReadPixels`, and the driver workaround in `PauseQueries`
//! that flushes before a virtual context switch. No query test uses them.

use std::cell::{Cell, RefCell};
use std::ops::Deref;
use std::rc::Rc;

use gpu_command_buffer_client_6::gl::{
    GL_ANY_SAMPLES_PASSED, GL_ANY_SAMPLES_PASSED_CONSERVATIVE, GL_TIMESTAMP_EXT,
    GL_TIME_ELAPSED_EXT, GL_TRANSFORM_FEEDBACK_PRIMITIVES_WRITTEN,
};
use gpu_command_buffer_s1::buffer::Buffer;
use gpu_command_buffer_s3::gl2_types::{GLenum, GLuint};
use ui_gl_s1::gl_bindings::{GL_GET_ERROR_QUERY_CHROMIUM, GL_SAMPLES_PASSED_ARB};
use ui_gl_s1::gpu_timing::{GpuTimer, GpuTimingClient, GpuTimingImpl};

use super::fakes::{
    write_disjoint_count, FakeDecoder, GL_QUERY_RESULT_AVAILABLE_EXT, GL_QUERY_RESULT_EXT,
};
use crate::query_manager::{Query, QueryEnvironment, QueryKind, QueryManager};

/// The per-manager state that the queries use: the decoder, the GPU timing client,
/// and the disjoint counter of `GLES2QueryManager`.
pub struct Gles2State {
    /// The decoder: its GL and its shared memory.
    pub decoder: Rc<FakeDecoder>,
    /// `gpu_timing_client_`.
    timing: Rc<GpuTimingClient>,
    /// `update_disjoints_continually_`.
    update_disjoints_continually: Cell<bool>,
    /// `disjoint_notify_shm_id_` and `disjoint_notify_shm_offset_`; `None` when
    /// no disjoint sync is set.
    disjoint_notify: Cell<Option<(i32, u32)>>,
    /// `disjoints_notified_`.
    disjoints_notified: Cell<u32>,
}

/// `GLES2QueryManager::SetDisjointSync` could not set the place. The C++ codes
/// are `error::kInvalidArguments` and `error::kOutOfBounds`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisjointSyncError {
    /// A sync is already set, or the ID is -1.
    InvalidArguments,
    /// The shared memory does not hold a `DisjointValueSync` there.
    OutOfBounds,
}

/// `GLES2QueryManager`: the queries of a context, with their GL calls.
pub struct Gles2QueryManager {
    manager: Rc<QueryManager>,
    state: Rc<Gles2State>,
}

impl Gles2QueryManager {
    /// `GLES2QueryManager(decoder, feature_info)`. Its timing client is made from
    /// `timing`, as `context->CreateGPUTimingClient()` does.
    pub fn new(decoder: Rc<FakeDecoder>, timing: &Rc<GpuTimingImpl>) -> Self {
        let env: Rc<dyn QueryEnvironment> = Rc::clone(&decoder.gl) as Rc<dyn QueryEnvironment>;
        let state = Rc::new(Gles2State {
            decoder,
            timing: timing.create_gpu_timing_client(),
            update_disjoints_continually: Cell::new(false),
            disjoint_notify: Cell::new(None),
            disjoints_notified: Cell::new(0),
        });
        Self {
            manager: QueryManager::new(env),
            state,
        }
    }

    /// `GLES2QueryManager::CreateQuery`: the GLES2 targets make their own
    /// queries. Other targets go to the base manager. The `QuerySync` is at
    /// `sync_offset` in `buffer`.
    pub fn create_query(
        &self,
        target: GLenum,
        client_id: GLuint,
        buffer: Rc<Buffer>,
        sync_offset: u32,
    ) -> Option<Rc<Query>> {
        let state = &self.state;
        let kind: Rc<dyn QueryKind> = match target {
            GL_GET_ERROR_QUERY_CHROMIUM => Rc::new(GetErrorQuery {
                state: Rc::clone(state),
            }),
            GL_TIME_ELAPSED_EXT => Rc::new(TimeElapsedQuery::new(state)),
            GL_TIMESTAMP_EXT => Rc::new(TimeStampQuery::new(state)),
            GL_ANY_SAMPLES_PASSED | GL_ANY_SAMPLES_PASSED_CONSERVATIVE => {
                Rc::new(IntegerQuery::new(state, target, false))
            }
            GL_TRANSFORM_FEEDBACK_PRIMITIVES_WRITTEN | GL_SAMPLES_PASSED_ARB => {
                Rc::new(IntegerQuery::new(state, target, true))
            }
            _ => {
                return self
                    .manager
                    .create_query(target, client_id, buffer, sync_offset);
            }
        };
        Some(
            self.manager
                .create_query_with_kind(target, client_id, buffer, sync_offset, kind),
        )
    }

    /// `ProcessFrameBeginUpdates()`.
    pub fn process_frame_begin_updates(&self) {
        if self.state.update_disjoints_continually.get() {
            update_disjoint_value(&self.state);
        }
    }

    /// `SetDisjointSync(shm_id, shm_offset)`: the place of the disjoint count.
    pub fn set_disjoint_sync(&self, shm_id: i32, shm_offset: u32) -> Result<(), DisjointSyncError> {
        if self.state.disjoint_notify.get().is_some() || shm_id == -1 {
            return Err(DisjointSyncError::InvalidArguments);
        }
        let Some(buffer) = self.state.decoder.shared_memory_at(shm_id, shm_offset, 4) else {
            return Err(DisjointSyncError::OutOfBounds);
        };
        write_disjoint_count(&buffer, shm_offset, 0);
        self.state.disjoints_notified.set(0);
        self.state.disjoint_notify.set(Some((shm_id, shm_offset)));
        Ok(())
    }
}

impl Deref for Gles2QueryManager {
    type Target = QueryManager;

    fn deref(&self) -> &QueryManager {
        &self.manager
    }
}

/// `GLES2QueryManager::UpdateDisjointValue()`: when the timer reports a disjoint,
/// the count in shared memory goes up. A place that is not valid is forgotten.
fn update_disjoint_value(state: &Gles2State) {
    let Some((shm_id, shm_offset)) = state.disjoint_notify.get() else {
        return;
    };
    if !state.timing.check_and_reset_timer_errors() {
        return;
    }
    state
        .disjoints_notified
        .set(state.disjoints_notified.get().wrapping_add(1));
    match state.decoder.shared_memory_at(shm_id, shm_offset, 4) {
        None => state.disjoint_notify.set(None),
        Some(buffer) => write_disjoint_count(&buffer, shm_offset, state.disjoints_notified.get()),
    }
}

/// `GLES2QueryManager::SafelyResetDisjointValue()`: it is only safe to reset the
/// disjoint value when no elapsed timer is active and the value is not updated
/// continually. The error state is reset without storing the result.
fn safely_reset_disjoint_value(state: &Gles2State, query: &Query) {
    if state.update_disjoints_continually.get() {
        return;
    }
    let elapsed_active = query
        .manager()
        .is_some_and(|manager| manager.get_active_query(GL_TIME_ELAPSED_EXT).is_some());
    if !elapsed_active {
        state.timing.check_and_reset_timer_errors();
    }
}

/// `AbstractIntegerQuery::End` and `Pause` have the pending queue in common:
/// the query waits for its result in the manager.
fn add_to_pending_queue(query: &Query, submit_count: i32) {
    if let (Some(manager), Some(this)) = (query.manager(), query.self_rc()) {
        manager.add_pending_query(&this, submit_count);
    }
}

/// `BooleanQuery` and `SummedIntegerQuery`: a query that has one GL query object
/// for each begin, and reads the results of all of them. `summed` is
/// `SummedIntegerQuery`, and otherwise the query is `BooleanQuery`.
struct IntegerQuery {
    state: Rc<Gles2State>,
    target: GLenum,
    summed: bool,
    /// `service_ids_`.
    service_ids: RefCell<Vec<GLuint>>,
}

impl IntegerQuery {
    /// `AbstractIntegerQuery(...)`: makes the first GL query object.
    fn new(state: &Rc<Gles2State>, target: GLenum, summed: bool) -> Self {
        let service_id = state.decoder.gl.gen_query();
        debug_assert_ne!(service_id, 0);
        Self {
            state: Rc::clone(state),
            target,
            summed,
            service_ids: RefCell::new(vec![service_id]),
        }
    }

    /// `AbstractIntegerQuery::AreAllResultsAvailable()`: the last query object.
    fn all_results_available(&self) -> bool {
        let Some(last) = self.service_ids.borrow().last().copied() else {
            return false;
        };
        let available = self
            .state
            .decoder
            .gl
            .get_query_object_uiv(last, GL_QUERY_RESULT_AVAILABLE_EXT);
        available != 0
    }
}

impl QueryKind for IntegerQuery {
    fn begin(&self, query: &Query, _manager: &QueryManager) {
        query.mark_as_active();
        let gl = &self.state.decoder.gl;
        let id = {
            let mut ids = self.service_ids.borrow_mut();
            // Delete all but the first one when beginning a new query.
            if ids.len() > 1 {
                let stale: Vec<GLuint> = ids[1..].to_vec();
                gl.delete_queries(&stale);
                ids.truncate(1);
            }
            ids.last().copied()
        };
        if let Some(id) = id {
            query.begin_query_helper(self.target, id);
        }
    }

    fn end(&self, query: &Query, _manager: &QueryManager, submit_count: i32) {
        query.end_query_helper(self.target);
        add_to_pending_queue(query, submit_count);
    }

    fn query_counter(&self, _query: &Query, _submit_count: i32) {
        panic!("QueryCounter is not supported by this query");
    }

    fn pause(&self, query: &Query) {
        query.mark_as_paused();
        query.end_query_helper(self.target);
    }

    fn resume(&self, query: &Query) {
        query.mark_as_active();
        let id = self.state.decoder.gl.gen_query();
        self.service_ids.borrow_mut().push(id);
        query.begin_query_helper(self.target, id);
    }

    fn process(&self, query: &Query, _manager: &QueryManager, _did_finish: bool) {
        if !self.all_results_available() {
            return;
        }
        let ids: Vec<GLuint> = self.service_ids.borrow().clone();
        let gl = &self.state.decoder.gl;
        if self.summed {
            let mut summed: GLuint = 0;
            for id in ids {
                summed = summed.wrapping_add(gl.get_query_object_uiv(id, GL_QUERY_RESULT_EXT));
            }
            query.mark_as_completed(u64::from(summed));
            return;
        }
        for id in ids {
            if gl.get_query_object_uiv(id, GL_QUERY_RESULT_EXT) != 0 {
                query.mark_as_completed(1);
                return;
            }
        }
        query.mark_as_completed(0);
    }

    fn destroy(&self, query: &Query, have_context: bool) {
        if have_context && !query.is_deleted() {
            let ids: Vec<GLuint> = std::mem::take(&mut *self.service_ids.borrow_mut());
            self.state.decoder.gl.delete_queries(&ids);
            query.mark_as_deleted();
        }
    }
}

/// `GetErrorQuery`: the result is the GL error at the end of the query. It is
/// complete at once, and never waits in the queue.
struct GetErrorQuery {
    state: Rc<Gles2State>,
}

impl QueryKind for GetErrorQuery {
    fn begin(&self, query: &Query, _manager: &QueryManager) {
        query.mark_as_active();
    }

    fn end(&self, query: &Query, _manager: &QueryManager, submit_count: i32) {
        query.mark_as_pending(submit_count);
        let error = self.state.decoder.get_gl_error();
        query.mark_as_completed(u64::from(error));
    }

    fn query_counter(&self, _query: &Query, _submit_count: i32) {
        panic!("QueryCounter is not supported by this query");
    }

    fn pause(&self, query: &Query) {
        query.mark_as_paused();
    }

    fn resume(&self, query: &Query) {
        query.mark_as_active();
    }

    fn process(&self, _query: &Query, _manager: &QueryManager, _did_finish: bool) {
        panic!("GetErrorQuery is never pending in the queue");
    }

    fn destroy(&self, query: &Query, _have_context: bool) {
        if !query.is_deleted() {
            query.mark_as_deleted();
        }
    }
}

/// `TimeElapsedQuery`: the time between begin and end, from a GPU timer.
struct TimeElapsedQuery {
    state: Rc<Gles2State>,
    /// `gpu_timer_`.
    gpu_timer: RefCell<Option<GpuTimer>>,
}

impl TimeElapsedQuery {
    /// `TimeElapsedQuery(...)`: `CreateGPUTimer(true)`.
    fn new(state: &Rc<Gles2State>) -> Self {
        Self {
            state: Rc::clone(state),
            gpu_timer: RefCell::new(Some(state.timing.create_gpu_timer(true))),
        }
    }
}

impl QueryKind for TimeElapsedQuery {
    fn begin(&self, query: &Query, _manager: &QueryManager) {
        // Reset the disjoint value before the query begins if it is safe.
        safely_reset_disjoint_value(&self.state, query);
        query.mark_as_active();
        if let Some(timer) = self.gpu_timer.borrow().as_ref() {
            timer.start();
        }
    }

    fn end(&self, query: &Query, _manager: &QueryManager, submit_count: i32) {
        if let Some(timer) = self.gpu_timer.borrow().as_ref() {
            timer.end();
        }
        add_to_pending_queue(query, submit_count);
    }

    fn query_counter(&self, _query: &Query, _submit_count: i32) {
        panic!("QueryCounter is not supported by TimeElapsedQuery");
    }

    fn pause(&self, query: &Query) {
        query.mark_as_paused();
    }

    fn resume(&self, query: &Query) {
        query.mark_as_active();
    }

    fn process(&self, query: &Query, _manager: &QueryManager, _did_finish: bool) {
        let timer = self.gpu_timer.borrow();
        let Some(timer) = timer.as_ref() else {
            return;
        };
        if !timer.is_available() {
            return;
        }
        // The disjoint check is the only one that validates this query.
        update_disjoint_value(&self.state);
        let micro_seconds = timer.get_delta_elapsed();
        let nano_seconds = micro_seconds.wrapping_mul(GPU_NANOSECONDS_PER_MICROSECOND) as u64;
        query.mark_as_completed(nano_seconds);
    }

    fn destroy(&self, _query: &Query, have_context: bool) {
        if let Some(timer) = self.gpu_timer.borrow_mut().as_mut() {
            timer.destroy(have_context);
        }
    }
}

/// `TimeStampQuery`: the GPU time at one point, from a GPU timer.
struct TimeStampQuery {
    state: Rc<Gles2State>,
    /// `gpu_timer_`.
    gpu_timer: RefCell<Option<GpuTimer>>,
}

impl TimeStampQuery {
    /// `TimeStampQuery(...)`: `CreateGPUTimer(false)`.
    fn new(state: &Rc<Gles2State>) -> Self {
        Self {
            state: Rc::clone(state),
            gpu_timer: RefCell::new(Some(state.timing.create_gpu_timer(false))),
        }
    }
}

impl QueryKind for TimeStampQuery {
    fn begin(&self, _query: &Query, _manager: &QueryManager) {
        panic!("Begin is not supported by TimeStampQuery");
    }

    fn end(&self, _query: &Query, _manager: &QueryManager, _submit_count: i32) {
        panic!("End is not supported by TimeStampQuery");
    }

    fn query_counter(&self, query: &Query, submit_count: i32) {
        // Reset the disjoint value before the query begins if it is safe.
        safely_reset_disjoint_value(&self.state, query);
        query.mark_as_active();
        // After a timestamp has begun, the disjoint value is checked every frame.
        self.state.update_disjoints_continually.set(true);
        if let Some(timer) = self.gpu_timer.borrow().as_ref() {
            timer.query_time_stamp();
        }
        add_to_pending_queue(query, submit_count);
    }

    fn pause(&self, query: &Query) {
        query.mark_as_paused();
    }

    fn resume(&self, query: &Query) {
        query.mark_as_active();
    }

    fn process(&self, query: &Query, _manager: &QueryManager, _did_finish: bool) {
        let timer = self.gpu_timer.borrow();
        let Some(timer) = timer.as_ref() else {
            return;
        };
        if !timer.is_available() {
            return;
        }
        update_disjoint_value(&self.state);
        let (start, end) = timer.get_start_end_timestamps();
        debug_assert_eq!(start, end);
        let nano_seconds = start.wrapping_mul(GPU_NANOSECONDS_PER_MICROSECOND) as u64;
        query.mark_as_completed(nano_seconds);
    }

    fn destroy(&self, _query: &Query, have_context: bool) {
        let timer = self.gpu_timer.borrow_mut().take();
        if let Some(mut timer) = timer {
            timer.destroy(have_context);
        }
    }
}

/// `base::Time::kNanosecondsPerMicrosecond`.
const GPU_NANOSECONDS_PER_MICROSECOND: i64 = 1000;
