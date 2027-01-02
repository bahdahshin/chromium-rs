// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use chromium_base::time::TimeDelta;

use super::*;

#[test]
fn constructor_zero_capacity() {
    // Zero-sized buffers are valid. In practice they are not used much, but
    // clients do not have to worry about null data pointers.
    let mut buffer = DataBuffer::new(0);
    assert!(buffer.data().is_empty());
    assert!(buffer.writable_data().is_empty());
    assert_eq!(0, buffer.size());
    assert_eq!(0, buffer.capacity());
    assert_eq!(0, buffer.data().len());
    assert_eq!(0, buffer.writable_data().len());
    assert!(!buffer.end_of_stream());
}

#[test]
fn constructor_non_zero_capacity() {
    const BUFFER_SIZE: usize = 10;
    let mut buffer = DataBuffer::new(BUFFER_SIZE);

    // Buffer should be properly initialized.
    assert_eq!(0, buffer.size());
    assert_eq!(BUFFER_SIZE, buffer.capacity());
    assert!(!buffer.end_of_stream());

    // The immutable data() only returns the part that was written to.
    assert!(buffer.data().is_empty());
    assert_eq!(0, buffer.data().len());

    // The mutable writable_data() returns the entire buffer.
    assert!(!buffer.writable_data().is_empty());
    assert_eq!(BUFFER_SIZE, buffer.writable_data().len());
}

#[test]
fn constructor_scoped_array() {
    const TEST_DATA: [u8; 8] = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77];
    // The data is passed, and both the data and the size are set.
    let mut buffer = DataBuffer::from_array(TEST_DATA.to_vec());
    assert_eq!(TEST_DATA.len(), buffer.size());
    assert_eq!(TEST_DATA.len(), buffer.capacity());
    assert_eq!(&TEST_DATA[..], buffer.data());
    let writable = buffer.writable_data().to_vec();
    assert_eq!(writable, buffer.data());
    assert!(!buffer.end_of_stream());
}

#[test]
fn copy_from() {
    const TEST_DATA: [u8; 8] = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77];
    let mut buffer = DataBuffer::copy_from(&TEST_DATA);
    assert_eq!(TEST_DATA.len(), buffer.size());
    assert!(!buffer.end_of_stream());

    // The data is copied, not just referred to.
    assert_eq!(buffer.data(), &TEST_DATA[..]);
    buffer.writable_data()[0] = 0xFF;
    assert_ne!(buffer.data(), &TEST_DATA[..]);
}

#[test]
fn create_eos_buffer() {
    let buffer = DataBuffer::create_eos_buffer();
    assert!(buffer.end_of_stream());
}

#[test]
fn timestamp() {
    const TIMESTAMP_A: TimeDelta = TimeDelta::from_micros(1337);
    const TIMESTAMP_B: TimeDelta = TimeDelta::from_micros(1234);
    let mut buffer = DataBuffer::new(0);
    assert_eq!(buffer.timestamp(), TimeDelta::ZERO);
    buffer.set_timestamp(TIMESTAMP_A);
    assert_eq!(buffer.timestamp(), TIMESTAMP_A);
    buffer.set_timestamp(TIMESTAMP_B);
    assert_eq!(buffer.timestamp(), TIMESTAMP_B);
}

#[test]
fn duration() {
    const DURATION_A: TimeDelta = TimeDelta::from_micros(1337);
    const DURATION_B: TimeDelta = TimeDelta::from_micros(1234);
    let mut buffer = DataBuffer::new(0);
    assert_eq!(buffer.duration(), TimeDelta::ZERO);
    buffer.set_duration(DURATION_A);
    assert_eq!(buffer.duration(), DURATION_A);
    buffer.set_duration(DURATION_B);
    assert_eq!(buffer.duration(), DURATION_B);
}

#[test]
fn reading_writing() {
    const DATA: &[u8] = b"hello";
    const NEW_DATA: &[u8] = b"chromium";

    // Create a DataBuffer.
    let mut buffer = DataBuffer::new(DATA.len());
    buffer.append(DATA);
    assert_eq!(buffer.writable_data().to_vec(), buffer.data());
    assert_eq!(buffer.data(), DATA);

    let buffer_two_size = NEW_DATA.len() + 10;
    let mut buffer_two = DataBuffer::new(buffer_two_size);
    buffer_two.append(NEW_DATA);
    assert_eq!(NEW_DATA.len(), buffer_two.size());
    assert_eq!(buffer_two.data(), NEW_DATA);
    let size = buffer_two.size();
    assert_eq!(buffer_two.data().get(..size), Some(NEW_DATA));

    // writable_data() also returns the uninitialized part of the buffer. Only
    // the part that was written to is compared.
    assert_eq!(buffer_two.writable_data().len(), buffer_two_size);
    assert_eq!(buffer_two.writable_data().get(..size), Some(NEW_DATA));
}
