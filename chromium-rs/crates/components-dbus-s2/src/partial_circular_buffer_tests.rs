// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webrtc_logging/common/partial_circular_buffer_unittest.cc`.

use crate::partial_circular_buffer::PartialCircularBuffer;

const WRAP_POSITION: u32 = 20;
const INPUT_DATA: [u8; 14] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14];
const OUTPUT_REF_DATA_WRAP: [u8; 52] = [
    // The 20 bytes in the non-wrapping part.
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 1, 2, 3, 4, 5, 6, 11, 12, 13, 14, 1, 2, 3, 4, 5,
    6, 7, 8, 9, 10, 11, 12, 13, 14, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14,
];
/// The size of the header, as `offsetof(BufferData, data)`.
const HEADER_SIZE: usize = 12;

/// A buffer of the header plus the data of the reference output.
fn new_buffer() -> Vec<u8> {
    vec![0u8; HEADER_SIZE + OUTPUT_REF_DATA_WRAP.len()]
}

/// Opens a writer over `buffer`, and writes `INPUT_DATA` `num` times.
fn write_to_buffer(buffer: &mut [u8], wrap_position: u32, append: bool, num: usize) {
    let mut pcb = PartialCircularBuffer::with_wrap(buffer, wrap_position, append);
    for _ in 0..num {
        pcb.write(&INPUT_DATA);
    }
}

#[test]
fn no_wrap_beginning_part_only() {
    let mut buffer = new_buffer();
    write_to_buffer(&mut buffer, WRAP_POSITION, false, 1);
    let mut pcb_read = PartialCircularBuffer::new(&mut buffer);
    let mut output_data = [0u8; INPUT_DATA.len()];
    assert_eq!(output_data.len(), pcb_read.read(&mut output_data));
    assert_eq!(INPUT_DATA, output_data);
    assert_eq!(0, pcb_read.read(&mut output_data));
}

#[test]
fn no_wrap_beginning_and_end_parts() {
    let mut buffer = new_buffer();
    write_to_buffer(&mut buffer, WRAP_POSITION, false, 2);
    let mut pcb_read = PartialCircularBuffer::new(&mut buffer);
    let mut output_data = [0u8; 2 * INPUT_DATA.len()];
    assert_eq!(output_data.len(), pcb_read.read(&mut output_data));
    let output_ref_data: [u8; 28] = [
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13,
        14,
    ];
    assert_eq!(output_ref_data, output_data);
    assert_eq!(0, pcb_read.read(&mut output_data));
}

#[test]
fn wrap_once() {
    let mut buffer = new_buffer();
    write_to_buffer(&mut buffer, WRAP_POSITION, false, 4);
    let mut pcb_read = PartialCircularBuffer::new(&mut buffer);
    let mut output_data = [0u8; OUTPUT_REF_DATA_WRAP.len()];
    assert_eq!(output_data.len(), pcb_read.read(&mut output_data));
    assert_eq!(OUTPUT_REF_DATA_WRAP, output_data);
    assert_eq!(0, pcb_read.read(&mut output_data));
}

#[test]
fn wrap_twice() {
    let mut buffer = new_buffer();
    write_to_buffer(&mut buffer, WRAP_POSITION, false, 7);
    let mut pcb_read = PartialCircularBuffer::new(&mut buffer);
    let mut output_data = [0u8; OUTPUT_REF_DATA_WRAP.len()];
    assert_eq!(output_data.len(), pcb_read.read(&mut output_data));
    assert_eq!(OUTPUT_REF_DATA_WRAP, output_data);
    assert_eq!(0, pcb_read.read(&mut output_data));
}

#[test]
fn wrap_once_smaller_output_buffer() {
    let mut buffer = new_buffer();
    write_to_buffer(&mut buffer, WRAP_POSITION, false, 4);
    let mut pcb_read = PartialCircularBuffer::new(&mut buffer);
    let mut output_data = [0u8; OUTPUT_REF_DATA_WRAP.len()];
    let size_per_read: usize = 16;
    let mut read = 0usize;
    while read + size_per_read <= output_data.len() {
        let chunk = output_data.get_mut(read..read + size_per_read);
        let Some(chunk) = chunk else {
            panic!("the chunk is in the output");
        };
        assert_eq!(size_per_read, pcb_read.read(chunk));
        read += size_per_read;
    }
    let rest = output_data.get_mut(read..);
    let Some(rest) = rest else {
        panic!("the rest is in the output");
    };
    assert_eq!(OUTPUT_REF_DATA_WRAP.len() - read, pcb_read.read(rest));
    assert_eq!(OUTPUT_REF_DATA_WRAP, output_data);
    assert_eq!(0, pcb_read.read(&mut output_data));
}

#[test]
fn wrap_once_with_append() {
    let mut buffer = new_buffer();
    write_to_buffer(&mut buffer, WRAP_POSITION, false, 2);
    write_to_buffer(&mut buffer, WRAP_POSITION, true, 2);
    let mut pcb_read = PartialCircularBuffer::new(&mut buffer);
    let mut output_data = [0u8; OUTPUT_REF_DATA_WRAP.len()];
    assert_eq!(output_data.len(), pcb_read.read(&mut output_data));
    assert_eq!(OUTPUT_REF_DATA_WRAP, output_data);
    assert_eq!(0, pcb_read.read(&mut output_data));
}

#[test]
fn wrap_twice_with_append() {
    let mut buffer = new_buffer();
    write_to_buffer(&mut buffer, WRAP_POSITION, false, 4);
    write_to_buffer(&mut buffer, WRAP_POSITION, true, 3);
    let mut pcb_read = PartialCircularBuffer::new(&mut buffer);
    let mut output_data = [0u8; OUTPUT_REF_DATA_WRAP.len()];
    assert_eq!(output_data.len(), pcb_read.read(&mut output_data));
    assert_eq!(OUTPUT_REF_DATA_WRAP, output_data);
    assert_eq!(0, pcb_read.read(&mut output_data));
}

#[test]
fn wrap_once_then_overwrite_with_no_wrap() {
    let mut buffer = new_buffer();
    write_to_buffer(&mut buffer, WRAP_POSITION, false, 4);
    write_to_buffer(&mut buffer, WRAP_POSITION, false, 1);
    let mut pcb_read = PartialCircularBuffer::new(&mut buffer);
    let mut output_data = [0u8; INPUT_DATA.len()];
    assert_eq!(output_data.len(), pcb_read.read(&mut output_data));
    assert_eq!(INPUT_DATA, output_data);
    assert_eq!(0, pcb_read.read(&mut output_data));
}

#[test]
fn wrap_twice_with_single_write() {
    const LARGE_SIZE: usize = INPUT_DATA.len() * 7;
    let mut large_input = [0u8; LARGE_SIZE];
    for chunk in large_input.chunks_exact_mut(INPUT_DATA.len()) {
        chunk.copy_from_slice(&INPUT_DATA);
    }
    let mut buffer = new_buffer();
    {
        let mut pcb_write = PartialCircularBuffer::with_wrap(&mut buffer, WRAP_POSITION, false);
        pcb_write.write(&large_input);
    }
    let mut pcb_read = PartialCircularBuffer::new(&mut buffer);
    let mut output_data = [0u8; OUTPUT_REF_DATA_WRAP.len()];
    assert_eq!(output_data.len(), pcb_read.read(&mut output_data));
    assert_eq!(OUTPUT_REF_DATA_WRAP, output_data);
    assert_eq!(0, pcb_read.read(&mut output_data));
}
