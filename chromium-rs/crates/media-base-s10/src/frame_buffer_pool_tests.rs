// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::sync::{Arc, Mutex, PoisonError};

use chromium_base::time::{TimeDelta, TimeTicks};

use super::{FrameBufferPool, TickClock, STALE_FRAME_LIMIT_SECS};

const BUFFER_SIZE: usize = 1024;

/// The C++ `SimpleTestTickClock`: a clock that moves only when told to.
#[derive(Debug, Default)]
struct TestTickClock {
    now: Mutex<TimeTicks>,
}

impl TestTickClock {
    fn advance(&self, delta: TimeDelta) {
        let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        *now = *now + delta;
    }
}

impl TickClock for TestTickClock {
    fn now_ticks(&self) -> TimeTicks {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[test]
fn basic_functionality() {
    let pool = FrameBufferPool::new(false);

    let buf1 = pool.get_frame_buffer(BUFFER_SIZE);
    let Some(buf1) = buf1 else {
        panic!("first buffer was not allocated");
    };
    assert!(!buf1.data().is_empty());
    buf1.data().fill(0);

    let buf2 = pool.get_frame_buffer(BUFFER_SIZE);
    let Some(buf2) = buf2 else {
        panic!("second buffer was not allocated");
    };
    assert!(!buf2.data().is_empty());
    assert_ne!(buf1.data().as_ptr(), buf2.data().as_ptr());
    buf2.data().fill(0);

    assert_eq!(2, pool.get_pool_size_for_testing());

    // Frames are not released immediately, so this should still show two.
    pool.release_frame_buffer(&buf2);
    assert_eq!(2, pool.get_pool_size_for_testing());

    let frame_release_cb = pool.create_frame_callback(&buf1);

    // Shutdown should release all memory that's not held by VideoFrames.
    pool.shutdown();
    assert_eq!(1, pool.get_pool_size_for_testing());

    buf1.data().fill(0);

    // This will release all memory since we're in the shutdown state.
    frame_release_cb();
    assert_eq!(0, pool.get_pool_size_for_testing());
}

#[test]
fn force_allocation_error() {
    let pool = FrameBufferPool::new(false);

    pool.force_allocation_error_for_testing();

    let buf1 = pool.get_frame_buffer(BUFFER_SIZE);
    assert!(buf1.is_none());
    pool.shutdown();
}

#[test]
fn zero_size_request_gives_an_empty_buffer() {
    // The C++ allocates only when the buffer is smaller than the request, so a
    // zero-size request on a new buffer gives an empty buffer, not a failure.
    let pool = FrameBufferPool::new(false);
    let buf = pool.get_frame_buffer(0).expect("buffer");
    assert!(buf.data().is_empty());
    assert_eq!(1, pool.get_pool_size_for_testing());
    pool.shutdown();
}

#[test]
fn deferred_destruction() {
    let pool = FrameBufferPool::new(false);

    let clock = Arc::new(TestTickClock::default());
    pool.set_tick_clock_for_testing(clock.clone());

    let buf1 = pool.get_frame_buffer(BUFFER_SIZE).expect("buf1");
    let buf2 = pool.get_frame_buffer(BUFFER_SIZE).expect("buf2");
    let buf3 = pool.get_frame_buffer(BUFFER_SIZE).expect("buf3");
    assert_eq!(3, pool.get_pool_size_for_testing());

    let frame_release_cb = pool.create_frame_callback(&buf1);
    pool.release_frame_buffer(&buf1);
    frame_release_cb();

    // Frame buffers should not be immediately deleted upon return.
    assert_eq!(3, pool.get_pool_size_for_testing());

    // Advance some time, but not enough to trigger expiration.
    clock.advance(TimeDelta::from_secs(STALE_FRAME_LIMIT_SECS / 2));

    // We should still have 3 frame buffers in the pool at this point.
    let frame_release_cb = pool.create_frame_callback(&buf2);
    pool.release_frame_buffer(&buf2);
    frame_release_cb();
    assert_eq!(3, pool.get_pool_size_for_testing());

    clock.advance(TimeDelta::from_secs(STALE_FRAME_LIMIT_SECS + 1));

    // All but this most recently released frame should remain now.
    let frame_release_cb = pool.create_frame_callback(&buf3);
    pool.release_frame_buffer(&buf3);
    frame_release_cb();
    assert_eq!(1, pool.get_pool_size_for_testing());

    pool.shutdown();
}

#[test]
fn does_clear_allocations() {
    let pool = FrameBufferPool::new(true);

    // Certainly this is not foolproof, but even flaky failures here indicate
    // that something is broken.
    let buf = pool.get_frame_buffer(BUFFER_SIZE).expect("buffer");
    let nonzero = buf.data().iter().any(|&byte| byte != 0);
    assert!(!nonzero);

    pool.shutdown();
}

#[test]
fn reuses_an_unused_buffer_of_the_right_size() {
    let pool = FrameBufferPool::new(false);
    let first = pool.get_frame_buffer(BUFFER_SIZE).expect("first");
    let first_ptr = first.data().as_ptr();
    pool.release_frame_buffer(&first);

    // The released buffer is reused, not a new one.
    let second = pool.get_frame_buffer(BUFFER_SIZE / 2).expect("second");
    assert_eq!(second.data().as_ptr(), first_ptr);
    assert_eq!(1, pool.get_pool_size_for_testing());
    pool.shutdown();
}

#[test]
fn grows_a_reused_buffer() {
    let pool = FrameBufferPool::new(false);
    let first = pool.get_frame_buffer(BUFFER_SIZE).expect("first");
    pool.release_frame_buffer(&first);

    let bigger = pool.get_frame_buffer(2 * BUFFER_SIZE).expect("bigger");
    assert_eq!(bigger.data().len(), 2 * BUFFER_SIZE);
    assert_eq!(1, pool.get_pool_size_for_testing());
    pool.shutdown();
}

#[test]
fn memory_dump_counts_used_and_reserved() {
    let pool = FrameBufferPool::new(false);
    let used = pool.get_frame_buffer(BUFFER_SIZE).expect("used");
    let released = pool.get_frame_buffer(2 * BUFFER_SIZE).expect("released");
    pool.release_frame_buffer(&released);

    let dump = pool.on_memory_dump().expect("dump before shutdown");
    assert_eq!(dump.reserved_bytes, 3 * BUFFER_SIZE);
    assert_eq!(dump.used_bytes, BUFFER_SIZE);
    drop(used);

    pool.shutdown();
    assert!(pool.on_memory_dump().is_none());
}

/// A `ProcessMemoryDump` that records the calls, for the dump tests.
#[derive(Default)]
struct RecordingDump {
    names: Vec<String>,
    scalars: Vec<(usize, String, String, u64)>,
    suballocations: Vec<(usize, String)>,
}

impl super::ProcessMemoryDump for RecordingDump {
    type Guid = usize;

    fn create_allocator_dump(&mut self, name: &str) -> usize {
        self.names.push(name.to_string());
        self.names.len() - 1
    }

    fn add_scalar(&mut self, dump: usize, name: &str, units: &str, value: u64) {
        self.scalars
            .push((dump, name.to_string(), units.to_string(), value));
    }

    fn add_suballocation(&mut self, dump: usize, target_node_name: &str) {
        self.suballocations
            .push((dump, target_node_name.to_string()));
    }
}

#[test]
fn memory_dump_provider_writes_both_dumps() {
    let pool = FrameBufferPool::new(false);
    let used = pool.get_frame_buffer(BUFFER_SIZE).expect("used");
    let released = pool.get_frame_buffer(2 * BUFFER_SIZE).expect("released");
    pool.release_frame_buffer(&released);
    let provider = super::FrameBufferMemoryDumpProvider::new(Arc::clone(&pool));

    let mut pmd = RecordingDump::default();
    assert!(provider.on_memory_dump(&mut pmd, Some("malloc")));

    let address = format!("{:X}", Arc::as_ptr(&pool) as usize);
    assert_eq!(
        pmd.names,
        vec![
            format!("media/frame_buffers/memory_pool/0x{address}"),
            format!("media/frame_buffers/memory_pool/used/0x{address}"),
        ]
    );
    assert_eq!(pmd.suballocations, vec![(0, "malloc".to_string())]);
    assert_eq!(
        pmd.scalars,
        vec![
            (
                0,
                "size".to_string(),
                "bytes".to_string(),
                3 * BUFFER_SIZE as u64
            ),
            (
                1,
                "size".to_string(),
                "bytes".to_string(),
                BUFFER_SIZE as u64
            ),
        ]
    );
    drop(used);

    pool.shutdown();
    let mut after = RecordingDump::default();
    assert!(!provider.on_memory_dump(&mut after, None));
    assert!(after.names.is_empty() && after.scalars.is_empty());
}

/// A registrar that records the registrations of the pool's dump provider.
#[derive(Default)]
struct RecordingRegistrar {
    registered: Mutex<Vec<Arc<super::FrameBufferMemoryDumpProvider>>>,
    unregistered: Mutex<usize>,
}

impl super::MemoryDumpRegistrar for RecordingRegistrar {
    fn register_dump_provider(&self, provider: Arc<super::FrameBufferMemoryDumpProvider>) {
        self.registered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(provider);
    }

    fn unregister_and_delete_dump_provider_soon(
        &self,
        provider: Arc<super::FrameBufferMemoryDumpProvider>,
    ) {
        let registered = self
            .registered
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        assert!(registered.iter().any(|p| Arc::ptr_eq(p, &provider)));
        *self
            .unregistered
            .lock()
            .unwrap_or_else(PoisonError::into_inner) += 1;
    }
}

#[test]
fn dump_provider_is_registered_once_at_the_first_buffer_and_unregistered_at_shutdown() {
    let registrar = Arc::new(RecordingRegistrar::default());
    let pool = FrameBufferPool::new_with_memory_dump_registrar(false, registrar.clone());
    assert!(registrar
        .registered
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_empty());

    let first = pool.get_frame_buffer(BUFFER_SIZE).expect("first");
    let second = pool.get_frame_buffer(BUFFER_SIZE).expect("second");
    assert_eq!(
        registrar
            .registered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len(),
        1
    );
    pool.release_frame_buffer(&first);
    pool.release_frame_buffer(&second);

    // The registered provider is the one that dumps this pool.
    let provider = registrar
        .registered
        .lock()
        .unwrap_or_else(PoisonError::into_inner)[0]
        .clone();
    let mut pmd = RecordingDump::default();
    assert!(provider.on_memory_dump(&mut pmd, None));
    assert_eq!(pmd.names.len(), 2);

    pool.shutdown();
    assert_eq!(
        *registrar
            .unregistered
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
        1
    );
}

#[test]
fn pool_without_registrar_registers_nothing() {
    let pool = FrameBufferPool::new(false);
    let handle = pool.get_frame_buffer(BUFFER_SIZE).expect("buffer");
    pool.release_frame_buffer(&handle);
    pool.shutdown();
}
