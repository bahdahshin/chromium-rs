// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/query_manager_unittest.cc`: the 15 tests of
//! `QueryManagerTest` and `QueryManagerTimerQueryTest`.
//!
//! The fixture has the fakes of [`fakes`] in place of the GL mock, the GPU
//! timing fake and the decoder, and the GLES2 queries of [`gles2`]. The expected
//! values are those of the C++ tests.

mod fakes;
mod gles2;

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::time::TestClock;
use gpu_command_buffer_client_6::gl::{GL_TIMESTAMP_EXT, GL_TIME_ELAPSED_EXT};
use gpu_command_buffer_s1::buffer::{make_memory_buffer, Buffer};
use gpu_command_buffer_s3::gl2_types::GLuint;
use ui_gl_s1::gl_bindings::{GL_GET_ERROR_QUERY_CHROMIUM, GL_SAMPLES_PASSED_ARB};
use ui_gl_s1::gpu_timing::{create_gpu_timing, GpuTimingGl, GpuTimingImpl};

use super::Query;
use fakes::{
    read_disjoint_count, read_query_sync, reset_query_sync, FakeDecoder, FakeGl, GlCall,
    GL_ANY_SAMPLES_PASSED_EXT, GL_QUERY_RESULT_AVAILABLE_EXT, GL_QUERY_RESULT_EXT,
};
use gles2::Gles2QueryManager;

/// `QueryManagerTest::kSharedMemoryOffset`.
const SHARED_MEMORY_OFFSET: u32 = 132;
/// `QueryManagerTest::kSharedMemory2Offset`.
const SHARED_MEMORY2_OFFSET: u32 = 232;
/// `QueryManagerTest::kSharedBufferSize`.
const SHARED_BUFFER_SIZE: u32 = 2048;
/// `QueryManagerTest::kInitialMemoryValue`.
const INITIAL_MEMORY_VALUE: u8 = 0xBD;
/// The ID of the first shared memory buffer.
const SHM1: i32 = 1;
/// The ID of the second shared memory buffer.
const SHM2: i32 = 2;
/// `base::Time::kNanosecondsPerMicrosecond`.
const NANOSECONDS_PER_MICROSECOND: u64 = 1000;
/// Whether the context has `GL_EXT_disjoint_timer_query`, for the timer tests.
const DISJOINT_TIMER_EXTENSION: bool = true;
/// `GL_INVALID_ENUM`, which is `0x0500` in the GL enum table of
/// `ui/gl/gl_enums_implementation_autogen.h`.
const GL_INVALID_ENUM: u32 = 0x0500;

/// `QueryManagerTest` with `QueryManagerTimerQueryTest`'s GPU timing: the
/// shared memory, the decoder and the GLES2 query manager.
struct Fixture {
    /// The CPU clock of the GPU timing fake.
    fake_cpu_time: Rc<Cell<i64>>,
    /// The fake GL, which is `decoder.gl`.
    gl: Rc<FakeGl>,
    decoder: Rc<FakeDecoder>,
    /// The GPU timing state of the context.
    timing: Rc<GpuTimingImpl>,
    /// `manager_`.
    manager: Gles2QueryManager,
    /// The buffer with ID [`SHM1`], which is `shared_memory_id_`.
    shm1: Rc<Buffer>,
    /// The buffer with ID [`SHM2`], which is `shared_memory2_id_`.
    shm2: Rc<Buffer>,
}

impl Fixture {
    /// `SetUpMockGL` on an ES 3.0 context. `disjoint` is whether the context has
    /// `GL_EXT_disjoint_timer_query`.
    fn new(disjoint: bool) -> Self {
        let fake_cpu_time = Rc::new(Cell::new(0));
        let gl = Rc::new(FakeGl::new(Rc::clone(&fake_cpu_time)));
        let decoder = Rc::new(FakeDecoder::new(Rc::clone(&gl)));
        let shm1 = initialized_buffer();
        let shm2 = initialized_buffer();
        decoder.register_shared_memory(SHM1, Rc::clone(&shm1));
        decoder.register_shared_memory(SHM2, Rc::clone(&shm2));
        let timing = create_gpu_timing(
            Rc::clone(&gl) as Rc<dyn GpuTimingGl>,
            Rc::new(TestClock::default()),
            disjoint,
            true,
        );
        let manager = Gles2QueryManager::new(Rc::clone(&decoder), &timing);
        Self {
            fake_cpu_time,
            gl,
            decoder,
            timing,
            manager,
            shm1,
            shm2,
        }
    }

    /// `decoder_->GetGLContext()->CreateGPUTimingClient()->SetCpuTimeForTesting(
    /// base::BindRepeating(&gl::GPUTimingFake::GetFakeCPUTime))`.
    fn set_cpu_time_for_testing(&self) {
        let cpu_time = Rc::clone(&self.fake_cpu_time);
        self.timing
            .set_cpu_time_for_testing(Rc::new(move || cpu_time.get()));
    }

    /// `CreateQuery(target, client_id, shm_id, shm_offset, service_id)`: when
    /// `service_id` is not 0, `glGenQueries` gives it.
    fn create_query(
        &self,
        target: u32,
        client_id: GLuint,
        shm_id: i32,
        shm_offset: u32,
        service_id: GLuint,
    ) -> Option<Rc<Query>> {
        create_query_on(
            &self.manager,
            &self.decoder,
            target,
            client_id,
            shm_id,
            shm_offset,
            service_id,
        )
    }

    /// `QueueQuery(query, service_id, submit_count)`: begins and ends the query,
    /// and checks the two GL calls that it makes.
    fn queue_query(&self, query: &Rc<Query>, service_id: GLuint, submit_count: i32) {
        self.gl.take_calls();
        self.manager.begin_query(query);
        self.manager.end_query(query, submit_count);
        assert_eq!(
            self.gl.take_calls(),
            vec![
                GlCall::BeginQuery {
                    target: query.target(),
                    id: service_id,
                },
                GlCall::EndQuery {
                    target: query.target(),
                },
            ]
        );
    }

    /// The `QuerySync` at `offset` in the first buffer: `process_count` and
    /// `result`.
    fn read_sync(&self, offset: u32) -> (i32, u64) {
        read_query_sync(&self.shm1, offset)
    }
}

impl Drop for Fixture {
    /// `TearDown()`: `manager_->Destroy(false)`.
    fn drop(&mut self) {
        self.manager.destroy(false);
    }
}

/// A shared memory buffer of [`SHARED_BUFFER_SIZE`] bytes, which is filled with
/// [`INITIAL_MEMORY_VALUE`] as the C++ `memset` does.
fn initialized_buffer() -> Rc<Buffer> {
    let buffer = make_memory_buffer(SHARED_BUFFER_SIZE, 8);
    let initial = vec![INITIAL_MEMORY_VALUE; SHARED_BUFFER_SIZE as usize];
    assert!(buffer.write_bytes(0, &initial));
    buffer
}

/// `QueryManagerTest::CreateQueryOnManager`. A `service_id` of 0 is not
/// generated, and a `None` is returned when the shared memory does not hold the
/// `QuerySync`.
fn create_query_on(
    manager: &Gles2QueryManager,
    decoder: &FakeDecoder,
    target: u32,
    client_id: GLuint,
    shm_id: i32,
    shm_offset: u32,
    service_id: GLuint,
) -> Option<Rc<Query>> {
    if service_id != 0 {
        decoder.gl.script_gen_query(service_id);
    }
    let buffer = decoder.shared_memory_at(shm_id, shm_offset, 12)?;
    manager.create_query(target, client_id, buffer, shm_offset)
}

/// Clears the `QuerySync` at `offset` in the first buffer, as the client does.
fn reset_sync(f: &Fixture, offset: u32) {
    reset_query_sync(&f.shm1, offset);
}

#[test]
fn query_manager_basic() {
    const CLIENT1_ID: GLuint = 1;
    const SERVICE1_ID: GLuint = 11;
    const CLIENT2_ID: GLuint = 2;
    let f = Fixture::new(false);

    assert!(!f.manager.have_pending_queries());
    // Check we can create a Query.
    let query = f
        .create_query(
            GL_ANY_SAMPLES_PASSED_EXT,
            CLIENT1_ID,
            SHM1,
            SHARED_MEMORY_OFFSET,
            SERVICE1_ID,
        )
        .expect("the query is made");
    // Check we can get the same Query.
    assert!(f
        .manager
        .get_query(CLIENT1_ID)
        .is_some_and(|found| Rc::ptr_eq(&found, &query)));
    // Check we get nothing for a non-existent query.
    assert!(f.manager.get_query(CLIENT2_ID).is_none());
    f.gl.take_calls();
    // Check we can delete the query.
    f.manager.remove_query(CLIENT1_ID);
    assert_eq!(
        f.gl.take_calls(),
        vec![GlCall::DeleteQueries(vec![SERVICE1_ID])]
    );
    // Check we get nothing for a non-existent query.
    assert!(f.manager.get_query(CLIENT1_ID).is_none());
    // Check query is deleted.
    assert!(query.is_deleted());
    assert!(!f.manager.have_pending_queries());
}

#[test]
fn query_manager_destroy() {
    const CLIENT1_ID: GLuint = 1;
    const SERVICE1_ID: GLuint = 11;
    let f = Fixture::new(false);

    // Create Query.
    let query = f
        .create_query(
            GL_ANY_SAMPLES_PASSED_EXT,
            CLIENT1_ID,
            SHM1,
            SHARED_MEMORY_OFFSET,
            SERVICE1_ID,
        )
        .expect("the query is made");
    f.gl.take_calls();
    f.manager.destroy(true);
    assert_eq!(
        f.gl.take_calls(),
        vec![GlCall::DeleteQueries(vec![SERVICE1_ID])]
    );
    // Check we get nothing for a non-existent query.
    assert!(f.manager.get_query(CLIENT1_ID).is_none());
    // Check query is deleted.
    assert!(query.is_deleted());
}

#[test]
fn query_manager_query_basic() {
    const CLIENT1_ID: GLuint = 1;
    const SERVICE1_ID: GLuint = 11;
    const TARGET: u32 = GL_ANY_SAMPLES_PASSED_EXT;
    let f = Fixture::new(false);

    // Create Query.
    let query = f
        .create_query(TARGET, CLIENT1_ID, SHM1, SHARED_MEMORY_OFFSET, SERVICE1_ID)
        .expect("the query is made");

    assert!(query.is_valid());
    assert!(!query.is_deleted());
    assert!(!query.is_pending());
    assert_eq!(TARGET, query.target());
}

#[test]
fn query_manager_process_pending_query() {
    const CLIENT1_ID: GLuint = 1;
    const SERVICE1_ID: GLuint = 11;
    const TARGET: u32 = GL_ANY_SAMPLES_PASSED_EXT;
    const SUBMIT_COUNT: i32 = 123;
    const RESULT: GLuint = 1;
    let f = Fixture::new(false);

    // Check nothing happens if there are no pending queries.
    f.manager.process_pending_queries(false);

    // Create Query.
    let query = f
        .create_query(TARGET, CLIENT1_ID, SHM1, SHARED_MEMORY_OFFSET, SERVICE1_ID)
        .expect("the query is made");

    // Setup shared memory like client would.
    reset_sync(&f, SHARED_MEMORY_OFFSET);

    // Queue it.
    f.queue_query(&query, SERVICE1_ID, SUBMIT_COUNT);
    assert!(query.is_pending());
    assert!(f.manager.have_pending_queries());

    // Process with return not available.
    // Expect 1 GL command.
    f.gl.script_available(SERVICE1_ID, &[0]);
    f.gl.take_calls();
    f.manager.process_pending_queries(false);
    assert_eq!(
        f.gl.take_calls(),
        vec![GlCall::GetQueryObjectuiv {
            id: SERVICE1_ID,
            pname: GL_QUERY_RESULT_AVAILABLE_EXT,
        }]
    );
    assert!(query.is_pending());
    assert_eq!(f.read_sync(SHARED_MEMORY_OFFSET), (0, 0));

    // Process with return available.
    // Expect 2 GL commands.
    f.gl.script_available(SERVICE1_ID, &[1]);
    f.gl.script_result(SERVICE1_ID, &[RESULT]);
    f.gl.take_calls();
    f.manager.process_pending_queries(false);
    assert_eq!(
        f.gl.take_calls(),
        vec![
            GlCall::GetQueryObjectuiv {
                id: SERVICE1_ID,
                pname: GL_QUERY_RESULT_AVAILABLE_EXT,
            },
            GlCall::GetQueryObjectuiv {
                id: SERVICE1_ID,
                pname: GL_QUERY_RESULT_EXT,
            },
        ]
    );
    assert!(!query.is_pending());
    assert_eq!(
        f.read_sync(SHARED_MEMORY_OFFSET),
        (SUBMIT_COUNT, u64::from(RESULT))
    );
    assert!(!f.manager.have_pending_queries());

    // Process with no queries.
    // Expect no GL commands.
    f.gl.take_calls();
    f.manager.process_pending_queries(false);
    assert!(f.gl.take_calls().is_empty());
}

#[test]
fn query_manager_process_pending_queries() {
    const CLIENT1_ID: GLuint = 1;
    const SERVICE1_ID: GLuint = 11;
    const CLIENT2_ID: GLuint = 2;
    const SERVICE2_ID: GLuint = 12;
    const CLIENT3_ID: GLuint = 3;
    const SERVICE3_ID: GLuint = 13;
    const TARGET: u32 = GL_ANY_SAMPLES_PASSED_EXT;
    const SUBMIT_COUNT1: i32 = 123;
    const SUBMIT_COUNT2: i32 = 123;
    const SUBMIT_COUNT3: i32 = 123;
    const RESULT1: GLuint = 1;
    const RESULT2: GLuint = 1;
    const RESULT3: GLuint = 1;
    let f = Fixture::new(false);

    // Setup shared memory like client would.
    let sync1 = SHARED_MEMORY_OFFSET;
    let sync2 = SHARED_MEMORY_OFFSET + 12;
    let sync3 = SHARED_MEMORY_OFFSET + 24;

    // Create Queries.
    let query1 = f
        .create_query(TARGET, CLIENT1_ID, SHM1, sync1, SERVICE1_ID)
        .expect("the query is made");
    let query2 = f
        .create_query(TARGET, CLIENT2_ID, SHM1, sync2, SERVICE2_ID)
        .expect("the query is made");
    let query3 = f
        .create_query(TARGET, CLIENT3_ID, SHM1, sync3, SERVICE3_ID)
        .expect("the query is made");
    assert!(!f.manager.have_pending_queries());

    reset_sync(&f, sync1);
    reset_sync(&f, sync2);
    reset_sync(&f, sync3);

    // Queue them.
    f.queue_query(&query1, SERVICE1_ID, SUBMIT_COUNT1);
    f.queue_query(&query2, SERVICE2_ID, SUBMIT_COUNT2);
    f.queue_query(&query3, SERVICE3_ID, SUBMIT_COUNT3);
    assert!(query1.is_pending());
    assert!(query2.is_pending());
    assert!(query3.is_pending());
    assert!(f.manager.have_pending_queries());

    // Process with return available for first 2 queries.
    // Expect 4 GL commands, then the availability of the third query.
    f.gl.script_available(SERVICE1_ID, &[1]);
    f.gl.script_result(SERVICE1_ID, &[RESULT1]);
    f.gl.script_available(SERVICE2_ID, &[1]);
    f.gl.script_result(SERVICE2_ID, &[RESULT2]);
    f.gl.script_available(SERVICE3_ID, &[0]);
    f.gl.take_calls();
    f.manager.process_pending_queries(false);
    assert_eq!(
        f.gl.take_calls(),
        vec![
            GlCall::GetQueryObjectuiv {
                id: SERVICE1_ID,
                pname: GL_QUERY_RESULT_AVAILABLE_EXT,
            },
            GlCall::GetQueryObjectuiv {
                id: SERVICE1_ID,
                pname: GL_QUERY_RESULT_EXT,
            },
            GlCall::GetQueryObjectuiv {
                id: SERVICE2_ID,
                pname: GL_QUERY_RESULT_AVAILABLE_EXT,
            },
            GlCall::GetQueryObjectuiv {
                id: SERVICE2_ID,
                pname: GL_QUERY_RESULT_EXT,
            },
            GlCall::GetQueryObjectuiv {
                id: SERVICE3_ID,
                pname: GL_QUERY_RESULT_AVAILABLE_EXT,
            },
        ]
    );
    assert!(!query1.is_pending());
    assert!(!query2.is_pending());
    assert!(query3.is_pending());
    assert_eq!(f.read_sync(sync1), (SUBMIT_COUNT1, u64::from(RESULT1)));
    assert_eq!(f.read_sync(sync2), (SUBMIT_COUNT2, u64::from(RESULT2)));
    assert_eq!(f.read_sync(sync3), (0, 0));
    assert!(f.manager.have_pending_queries());

    // Process with renaming query. No result.
    // Expect 1 GL command.
    f.gl.script_available(SERVICE3_ID, &[0]);
    f.gl.take_calls();
    f.manager.process_pending_queries(false);
    assert_eq!(
        f.gl.take_calls(),
        vec![GlCall::GetQueryObjectuiv {
            id: SERVICE3_ID,
            pname: GL_QUERY_RESULT_AVAILABLE_EXT,
        }]
    );
    assert!(query3.is_pending());
    assert_eq!(f.read_sync(sync3), (0, 0));
    assert!(f.manager.have_pending_queries());

    // Process with renaming query. With result.
    // Expect 2 GL commands.
    f.gl.script_available(SERVICE3_ID, &[1]);
    f.gl.script_result(SERVICE3_ID, &[RESULT3]);
    f.manager.process_pending_queries(false);
    assert!(!query3.is_pending());
    assert_eq!(f.read_sync(sync3), (SUBMIT_COUNT3, u64::from(RESULT3)));
    assert!(!f.manager.have_pending_queries());
}

#[test]
fn query_manager_exit_with_pending_query() {
    const CLIENT1_ID: GLuint = 1;
    const SERVICE1_ID: GLuint = 11;
    const TARGET: u32 = GL_ANY_SAMPLES_PASSED_EXT;
    const SUBMIT_COUNT: i32 = 123;
    let f = Fixture::new(false);

    // Create Query.
    let query = f
        .create_query(TARGET, CLIENT1_ID, SHM1, SHARED_MEMORY_OFFSET, SERVICE1_ID)
        .expect("the query is made");

    // Queue it.
    f.queue_query(&query, SERVICE1_ID, SUBMIT_COUNT);
}

/// `QueryManagerTimerQueryTest::TimeElapsedQuery`.
#[test]
fn timer_query_time_elapsed_query() {
    const CLIENT1_ID: GLuint = 1;
    const TARGET: u32 = GL_TIME_ELAPSED_EXT;
    const SUBMIT_COUNT: i32 = 123;
    let f = Fixture::new(DISJOINT_TIMER_EXTENSION);
    f.set_cpu_time_for_testing();

    let query = f
        .create_query(TARGET, CLIENT1_ID, SHM1, SHARED_MEMORY_OFFSET, 0)
        .expect("the query is made");

    f.gl.set_current_gl_time(200 * NANOSECONDS_PER_MICROSECOND as i64);
    f.manager.begin_query(&query);
    f.gl.set_current_gl_time(300 * NANOSECONDS_PER_MICROSECOND as i64);
    f.manager.end_query(&query, SUBMIT_COUNT);
    f.manager.process_pending_queries(false);

    assert!(query.is_finished());

    let expected_result = 100 * NANOSECONDS_PER_MICROSECOND;
    assert_eq!(expected_result, f.read_sync(SHARED_MEMORY_OFFSET).1);

    f.manager.destroy(false);
}

/// `QueryManagerTimerQueryTest::TimeElapsedPauseResume`.
#[test]
fn timer_query_time_elapsed_pause_resume() {
    const CLIENT1_ID: GLuint = 1;
    const TARGET: u32 = GL_TIME_ELAPSED_EXT;
    const SUBMIT_COUNT: i32 = 123;
    let f = Fixture::new(DISJOINT_TIMER_EXTENSION);
    f.set_cpu_time_for_testing();

    let query = f
        .create_query(TARGET, CLIENT1_ID, SHM1, SHARED_MEMORY_OFFSET, 0)
        .expect("the query is made");

    f.gl.set_current_gl_time(200 * NANOSECONDS_PER_MICROSECOND as i64);
    f.manager.begin_query(&query);

    // Pause and Resume here.
    f.gl.set_current_gl_time(300 * NANOSECONDS_PER_MICROSECOND as i64);
    f.manager.pause_queries();

    f.gl.set_current_gl_time(400 * NANOSECONDS_PER_MICROSECOND as i64);
    f.manager.resume_queries();

    f.gl.set_current_gl_time(500 * NANOSECONDS_PER_MICROSECOND as i64);
    f.manager.end_query(&query, SUBMIT_COUNT);

    f.manager.process_pending_queries(false);
    assert!(query.is_finished());

    let expected_result = 300 * NANOSECONDS_PER_MICROSECOND;
    assert_eq!(expected_result, f.read_sync(SHARED_MEMORY_OFFSET).1);

    // Make sure next query works properly.
    f.gl.set_current_gl_time(600 * NANOSECONDS_PER_MICROSECOND as i64);
    f.manager.begin_query(&query);
    f.gl.set_current_gl_time(700 * NANOSECONDS_PER_MICROSECOND as i64);
    f.manager.end_query(&query, SUBMIT_COUNT + 1);
    f.manager.process_pending_queries(false);

    assert!(query.is_finished());

    let expected_result2 = 100 * NANOSECONDS_PER_MICROSECOND;
    assert_eq!(expected_result2, f.read_sync(SHARED_MEMORY_OFFSET).1);

    f.manager.destroy(false);
}

/// `QueryManagerTimerQueryTest::TimeElapsedDisjoint`.
#[test]
fn timer_query_time_elapsed_disjoint() {
    const CLIENT1_ID: GLuint = 1;
    const TARGET: u32 = GL_TIME_ELAPSED_EXT;
    const SUBMIT_COUNT: i32 = 123;
    let f = Fixture::new(DISJOINT_TIMER_EXTENSION);
    f.set_cpu_time_for_testing();

    assert!(f
        .manager
        .set_disjoint_sync(SHM2, SHARED_MEMORY2_OFFSET)
        .is_ok());

    let current_disjoint_value = read_disjoint_count(&f.shm2, SHARED_MEMORY2_OFFSET);
    assert_eq!(0, current_disjoint_value);

    let query = f
        .create_query(TARGET, CLIENT1_ID, SHM1, SHARED_MEMORY_OFFSET, 0)
        .expect("the query is made");

    // Disjoint happening before the query should not trigger a disjoint event.
    f.gl.set_disjoint();

    f.manager.begin_query(&query);
    f.manager.end_query(&query, SUBMIT_COUNT);
    f.manager.process_pending_queries(false);

    assert!(query.is_finished());
    assert_eq!(
        current_disjoint_value,
        read_disjoint_count(&f.shm2, SHARED_MEMORY2_OFFSET)
    );

    // Disjoint happening during query should trigger disjoint event.
    f.manager.begin_query(&query);
    f.gl.set_disjoint();
    f.manager.end_query(&query, SUBMIT_COUNT);
    f.manager.process_pending_queries(false);

    assert!(query.is_finished());
    assert_ne!(
        current_disjoint_value,
        read_disjoint_count(&f.shm2, SHARED_MEMORY2_OFFSET)
    );

    f.manager.destroy(false);
}

/// `QueryManagerTimerQueryTest::TimeStampQuery`.
#[test]
fn timer_query_time_stamp_query() {
    const CLIENT1_ID: GLuint = 1;
    const TARGET: u32 = GL_TIMESTAMP_EXT;
    const SUBMIT_COUNT: i32 = 123;
    let f = Fixture::new(DISJOINT_TIMER_EXTENSION);
    f.set_cpu_time_for_testing();

    let query = f
        .create_query(TARGET, CLIENT1_ID, SHM1, SHARED_MEMORY_OFFSET, 0)
        .expect("the query is made");

    let expected_result = 100 * NANOSECONDS_PER_MICROSECOND;
    f.gl.set_current_gl_time(expected_result as i64);
    f.manager.query_counter(&query, SUBMIT_COUNT);
    f.manager.process_pending_queries(false);

    assert_eq!(expected_result, f.read_sync(SHARED_MEMORY_OFFSET).1);

    f.manager.destroy(false);
}

/// `QueryManagerTimerQueryTest::TimeStampQueryPending`.
#[test]
fn timer_query_time_stamp_query_pending() {
    const CLIENT1_ID: GLuint = 1;
    const TARGET: u32 = GL_TIMESTAMP_EXT;
    const SUBMIT_COUNT: i32 = 123;
    let f = Fixture::new(DISJOINT_TIMER_EXTENSION);
    f.set_cpu_time_for_testing();

    let query = f
        .create_query(TARGET, CLIENT1_ID, SHM1, SHARED_MEMORY_OFFSET, 0)
        .expect("the query is made");

    let expected_result = 100 * NANOSECONDS_PER_MICROSECOND;
    f.gl.set_current_gl_time(expected_result as i64);
    f.manager.query_counter(&query, SUBMIT_COUNT);
    assert!(query.is_pending());
    f.manager.query_counter(&query, SUBMIT_COUNT);
    f.manager.process_pending_queries(false);

    assert_eq!(expected_result, f.read_sync(SHARED_MEMORY_OFFSET).1);

    f.manager.destroy(false);
}

/// `QueryManagerTimerQueryTest::TimeStampDisjoint`.
#[test]
fn timer_query_time_stamp_disjoint() {
    const CLIENT1_ID: GLuint = 1;
    const TARGET: u32 = GL_TIMESTAMP_EXT;
    const SUBMIT_COUNT: i32 = 123;
    let f = Fixture::new(DISJOINT_TIMER_EXTENSION);
    f.set_cpu_time_for_testing();

    assert!(f
        .manager
        .set_disjoint_sync(SHM2, SHARED_MEMORY2_OFFSET)
        .is_ok());

    let current_disjoint_value = read_disjoint_count(&f.shm2, SHARED_MEMORY2_OFFSET);
    assert_eq!(0, current_disjoint_value);

    let query = f
        .create_query(TARGET, CLIENT1_ID, SHM1, SHARED_MEMORY_OFFSET, 0)
        .expect("the query is made");

    // Disjoint happening before the query should not trigger a disjoint event.
    f.gl.set_disjoint();

    f.manager.query_counter(&query, SUBMIT_COUNT);
    f.manager.process_pending_queries(false);

    assert!(query.is_finished());
    assert_eq!(
        current_disjoint_value,
        read_disjoint_count(&f.shm2, SHARED_MEMORY2_OFFSET)
    );

    // Disjoint happening during query should trigger disjoint event.
    f.manager.query_counter(&query, SUBMIT_COUNT);
    f.gl.set_disjoint();
    f.manager.process_pending_queries(false);

    assert!(query.is_finished());
    assert_ne!(
        current_disjoint_value,
        read_disjoint_count(&f.shm2, SHARED_MEMORY2_OFFSET)
    );

    f.manager.destroy(false);
}

/// `QueryManagerTimerQueryTest::DisjointContinualTest`.
#[test]
fn timer_query_disjoint_continual_test() {
    const CLIENT1_ID: GLuint = 1;
    const TARGET: u32 = GL_TIMESTAMP_EXT;
    const SUBMIT_COUNT: i32 = 123;
    let f = Fixture::new(DISJOINT_TIMER_EXTENSION);
    f.set_cpu_time_for_testing();

    assert!(f
        .manager
        .set_disjoint_sync(SHM2, SHARED_MEMORY2_OFFSET)
        .is_ok());

    let current_disjoint_value = read_disjoint_count(&f.shm2, SHARED_MEMORY2_OFFSET);
    assert_eq!(0, current_disjoint_value);

    // Disjoint value should not be updated until we have a timestamp query.
    f.gl.set_disjoint();
    f.manager.process_frame_begin_updates();
    assert_eq!(
        current_disjoint_value,
        read_disjoint_count(&f.shm2, SHARED_MEMORY2_OFFSET)
    );

    let query = f
        .create_query(TARGET, CLIENT1_ID, SHM1, SHARED_MEMORY_OFFSET, 0)
        .expect("the query is made");

    f.manager.query_counter(&query, SUBMIT_COUNT);
    f.manager.process_pending_queries(false);

    assert_eq!(
        current_disjoint_value,
        read_disjoint_count(&f.shm2, SHARED_MEMORY2_OFFSET)
    );
    f.gl.set_disjoint();
    f.manager.process_frame_begin_updates();
    assert_ne!(
        current_disjoint_value,
        read_disjoint_count(&f.shm2, SHARED_MEMORY2_OFFSET)
    );

    f.manager.destroy(false);
}

/// `QueryManagerTest::GetErrorQuery`: the query has its own GLES2 manager.
#[test]
fn query_manager_get_error_query() {
    const CLIENT1_ID: GLuint = 1;
    const TARGET: u32 = GL_GET_ERROR_QUERY_CHROMIUM;
    const SUBMIT_COUNT: i32 = 123;
    let f = Fixture::new(false);

    let manager = Gles2QueryManager::new(Rc::clone(&f.decoder), &f.timing);

    let query = create_query_on(
        &manager,
        &f.decoder,
        TARGET,
        CLIENT1_ID,
        SHM1,
        SHARED_MEMORY_OFFSET,
        0,
    )
    .expect("the query is made");

    // Setup shared memory like client would.
    reset_sync(&f, SHARED_MEMORY_OFFSET);

    manager.begin_query(&query);

    f.decoder.script_gl_error(GL_INVALID_ENUM);
    manager.end_query(&query, SUBMIT_COUNT);
    assert!(!query.is_pending());

    assert_eq!(
        u64::from(GL_INVALID_ENUM),
        f.read_sync(SHARED_MEMORY_OFFSET).1
    );

    manager.destroy(false);
}

/// `QueryManagerTest::OcclusionQuery`: `GL_SAMPLES_PASSED_ARB` with its own
/// GLES2 manager.
#[test]
fn query_manager_occlusion_query() {
    const CLIENT1_ID: GLuint = 1;
    const SERVICE1_ID: GLuint = 11;
    const TARGET: u32 = GL_SAMPLES_PASSED_ARB;
    const SUBMIT_COUNT: i32 = 123;
    let f = Fixture::new(false);

    let manager = Gles2QueryManager::new(Rc::clone(&f.decoder), &f.timing);

    let query = create_query_on(
        &manager,
        &f.decoder,
        TARGET,
        CLIENT1_ID,
        SHM1,
        SHARED_MEMORY_OFFSET,
        SERVICE1_ID,
    )
    .expect("the query is made");

    f.gl.take_calls();
    manager.begin_query(&query);
    manager.end_query(&query, SUBMIT_COUNT);
    assert_eq!(
        f.gl.take_calls(),
        vec![
            GlCall::BeginQuery {
                target: GL_SAMPLES_PASSED_ARB,
                id: SERVICE1_ID,
            },
            GlCall::EndQuery {
                target: GL_SAMPLES_PASSED_ARB,
            },
        ]
    );
    manager.destroy(false);
}
