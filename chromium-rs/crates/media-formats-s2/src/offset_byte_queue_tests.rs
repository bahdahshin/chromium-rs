// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/common/offset_byte_queue_unittest.cc`.

use crate::offset_byte_queue::OffsetByteQueue;

/// The fixture: two pushes of 0..=255, then 384 bytes popped. The queue starts
/// with 128 bytes at offset 384.
fn setup() -> OffsetByteQueue {
    let buf: Vec<u8> = (0..=255).collect();
    let mut queue = OffsetByteQueue::new();
    assert!(queue.push(&buf), "Test should not hit OOM");
    assert!(queue.push(&buf), "Test should not hit OOM");
    queue.pop(384);
    queue
}

#[test]
fn set_up() {
    let queue = setup();
    assert_eq!(384, queue.head());
    assert_eq!(512, queue.tail());
    let buf = queue.data();
    assert_eq!(128, buf.len());
    assert_eq!(Some(&128), buf.first());
    assert_eq!(Some(&255), buf.last());
}

#[test]
fn peek_at() {
    let queue = setup();
    let buf = queue.data_at(400);
    assert_eq!(
        queue.tail() - 400,
        i64::try_from(buf.len()).expect("length")
    );
    assert_eq!(400 - 256, i64::from(buf[0]));
    let buf = queue.data_at(512);
    assert!(buf.is_empty());
}

#[test]
fn trim() {
    let mut queue = setup();
    assert!(queue.trim(128));
    assert!(queue.trim(384));
    assert_eq!(384, queue.head());
    assert_eq!(512, queue.tail());
    assert!(queue.trim(400));
    assert_eq!(400, queue.head());
    assert_eq!(512, queue.tail());
    let buf = queue.data_at(400);
    assert_eq!(
        queue.tail() - 400,
        i64::try_from(buf.len()).expect("length")
    );
    assert_eq!(400 - 256, i64::from(buf[0]));

    // Trimming to the exact end of the buffer should return 'true'. This
    // accommodates EOS cases.
    assert!(queue.trim(512));
    assert_eq!(512, queue.head());
    assert!(queue.data().is_empty());

    // Trimming past the end of the buffer should return 'false'; we haven't seen
    // the preceding bytes.
    assert!(!queue.trim(513));
    // However, doing that shouldn't affect the EOS case. Only adding new data
    // should alter this behavior.
    assert!(queue.trim(512));
}
