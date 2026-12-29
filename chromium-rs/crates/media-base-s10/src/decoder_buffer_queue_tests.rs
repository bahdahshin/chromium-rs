// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use media_base_s5::decoder_buffer::DecoderBuffer;

use super::DecoderBufferQueue;
use crate::time_util::seconds;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;

/// The C++ `ToTimeDelta`: a negative value is no timestamp.
fn to_time_delta(seconds_value: i64) -> TimeDelta {
    if seconds_value < 0 {
        return NO_TIMESTAMP;
    }
    seconds(seconds_value)
}

fn create_buffer(timestamp: i64) -> Rc<DecoderBuffer> {
    create_buffer_with_size(timestamp, 0)
}

fn create_buffer_with_size(timestamp: i64, size: usize) -> Rc<DecoderBuffer> {
    let mut buffer = DecoderBuffer::new(size);
    buffer.set_timestamp(to_time_delta(timestamp));
    buffer.set_duration(to_time_delta(0));
    Rc::new(buffer)
}

fn expected_memory_usage(number_of_buffers: usize, data_size: usize) -> usize {
    number_of_buffers * std::mem::size_of::<DecoderBuffer>() + data_size
}

fn secs(delta: TimeDelta) -> i64 {
    delta.in_secs()
}

#[test]
fn is_empty() {
    let mut queue = DecoderBufferQueue::new();
    assert!(queue.is_empty());

    queue.push(create_buffer(0));
    assert!(!queue.is_empty());
}

#[test]
fn clear() {
    let mut queue = DecoderBufferQueue::new();
    queue.push(create_buffer(0));
    queue.push(create_buffer(1));
    assert!(!queue.is_empty());
    assert_eq!(1, secs(queue.duration()));

    queue.clear();
    assert!(queue.is_empty());
    assert_eq!(0, secs(queue.duration()));
}

#[test]
fn duration() {
    let mut queue = DecoderBufferQueue::new();
    assert_eq!(0, secs(queue.duration()));

    queue.push(create_buffer(0));
    assert_eq!(0, secs(queue.duration()));

    queue.push(create_buffer(1));
    assert_eq!(1, secs(queue.duration()));

    queue.push(create_buffer(2));
    assert_eq!(2, secs(queue.duration()));

    queue.push(create_buffer(4));
    assert_eq!(4, secs(queue.duration()));

    queue.pop();
    assert_eq!(3, secs(queue.duration()));

    queue.pop();
    assert_eq!(2, secs(queue.duration()));

    queue.pop();
    assert_eq!(0, secs(queue.duration()));

    queue.pop();
    assert_eq!(0, secs(queue.duration()));
}

#[test]
fn duration_out_of_order() {
    let mut queue = DecoderBufferQueue::new();
    queue.push(create_buffer(10));
    queue.push(create_buffer(12));
    assert_eq!(2, secs(queue.duration()));

    // Out of order: duration shouldn't change.
    queue.push(create_buffer(8));
    assert_eq!(2, secs(queue.duration()));

    // Removing first buffer should leave the second buffer as the only buffer
    // included in the duration calculation.
    queue.pop();
    assert_eq!(0, secs(queue.duration()));

    // Removing second buffer leaves the out-of-order buffer. It shouldn't be
    // included in duration calculations.
    queue.pop();
    assert_eq!(0, secs(queue.duration()));

    // Push a still-too-early buffer. It shouldn't be included in duration
    // calculations.
    queue.push(create_buffer(11));
    assert_eq!(0, secs(queue.duration()));

    // Push a buffer that's after the earliest valid time. It's a singular valid
    // buffer so duration is still zero.
    queue.push(create_buffer(14));
    assert_eq!(0, secs(queue.duration()));

    // Push a second valid buffer. We should now have a duration.
    queue.push(create_buffer(17));
    assert_eq!(3, secs(queue.duration()));
}

#[test]
fn duration_no_timestamp() {
    // Buffers with no timestamp don't affect duration.
    let mut queue = DecoderBufferQueue::new();
    queue.push(create_buffer(0));
    queue.push(create_buffer(4));
    assert_eq!(4, secs(queue.duration()));

    queue.push(create_buffer(-1));
    assert_eq!(4, secs(queue.duration()));

    queue.push(create_buffer(6));
    assert_eq!(6, secs(queue.duration()));

    queue.pop();
    assert_eq!(2, secs(queue.duration()));

    queue.pop();
    assert_eq!(0, secs(queue.duration()));

    queue.pop();
    assert_eq!(0, secs(queue.duration()));

    queue.pop();
    assert_eq!(0, secs(queue.duration()));
}

#[test]
fn memory_usage() {
    let mut queue = DecoderBufferQueue::new();
    assert_eq!(queue.memory_usage_in_bytes(), 0);

    queue.push(create_buffer_with_size(0, 0));
    assert_eq!(queue.memory_usage_in_bytes(), expected_memory_usage(1, 0));

    queue.pop();
    assert_eq!(queue.memory_usage_in_bytes(), 0);

    queue.push(create_buffer_with_size(1, 1200));
    assert_eq!(
        queue.memory_usage_in_bytes(),
        expected_memory_usage(1, 1200)
    );

    queue.push(create_buffer_with_size(2, 1000));
    assert_eq!(
        queue.memory_usage_in_bytes(),
        expected_memory_usage(2, 2200)
    );

    queue.pop();
    assert_eq!(
        queue.memory_usage_in_bytes(),
        expected_memory_usage(1, 1000)
    );

    queue.push(create_buffer_with_size(3, 999));
    queue.push(create_buffer_with_size(4, 999));
    assert_eq!(
        queue.memory_usage_in_bytes(),
        expected_memory_usage(3, 2998)
    );

    queue.clear();
    assert_eq!(queue.memory_usage_in_bytes(), expected_memory_usage(0, 0));

    queue.push(create_buffer_with_size(5, 1400));
    assert_eq!(
        queue.memory_usage_in_bytes(),
        expected_memory_usage(1, 1400)
    );
}

#[test]
fn move_constructor_and_assignment() {
    // A Rust move leaves the source unusable, so the C++ moved-from queue is
    // checked as `std::mem::take()`, which leaves the default (empty) queue.
    let mut src = DecoderBufferQueue::new();
    src.push(create_buffer_with_size(2, 500));
    src.push(create_buffer_with_size(5, 700));
    let expected_mem = expected_memory_usage(2, 1200);
    assert_eq!(src.memory_usage_in_bytes(), expected_mem);
    assert_eq!(secs(src.duration()), 3);

    let mut moved_ctor = std::mem::take(&mut src);
    assert!(src.is_empty());
    assert_eq!(src.queue_size(), 0);
    assert_eq!(src.memory_usage_in_bytes(), 0);
    assert_eq!(secs(src.duration()), 0);
    assert_eq!(moved_ctor.queue_size(), 2);
    assert_eq!(moved_ctor.memory_usage_in_bytes(), expected_mem);
    assert_eq!(secs(moved_ctor.duration()), 3);

    // The moved-from queue resets `earliest_valid_timestamp` and remains
    // reusable with timestamps earlier than the moved buffers (2s, 5s).
    src.push(create_buffer_with_size(1, 100));
    src.push(create_buffer_with_size(3, 100));
    assert_eq!(src.queue_size(), 2);
    assert_eq!(secs(src.duration()), 2);

    let mut moved_assign = DecoderBufferQueue::new();
    moved_assign.push(create_buffer_with_size(0, 50));
    moved_assign = std::mem::take(&mut moved_ctor);
    assert!(moved_ctor.is_empty());
    assert_eq!(moved_ctor.memory_usage_in_bytes(), 0);
    assert_eq!(moved_assign.queue_size(), 2);
    assert_eq!(moved_assign.memory_usage_in_bytes(), expected_mem);
    assert_eq!(secs(moved_assign.duration()), 3);

    moved_ctor.push(create_buffer_with_size(1, 100));
    moved_ctor.push(create_buffer_with_size(4, 100));
    assert_eq!(secs(moved_ctor.duration()), 3);

    assert_eq!(secs(moved_assign.pop().timestamp()), 2);
    assert_eq!(secs(moved_assign.pop().timestamp()), 5);
    assert!(moved_assign.is_empty());
    assert_eq!(moved_assign.memory_usage_in_bytes(), 0);
}
