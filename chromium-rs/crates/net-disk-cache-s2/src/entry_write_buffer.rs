// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/entry_write_buffer.h` and `.cc`.
//!
//! C++ move operations leave the source with no buffers, size 0 and offset 0.
//! In Rust a move is a move, and the source cannot be read afterwards. The
//! same state is left by `std::mem::take`, which the tests use.

use std::rc::Rc;

use net_base_s4::io_buffer::IOBuffer;

/// `EntryWriteBuffer`: the buffers of one write to an entry.
#[derive(Default)]
pub struct EntryWriteBuffer {
    pub buffers: Vec<Rc<dyn IOBuffer>>,
    pub size: i32,
    pub offset: i64,
}

impl EntryWriteBuffer {
    /// `EntryWriteBuffer(scoped_refptr<IOBuffer> buffer, int size, int64_t
    /// offset)`. A null buffer is not added.
    pub fn new(buffer: Option<Rc<dyn IOBuffer>>, size: i32, offset: i64) -> Self {
        let mut buffers = Vec::new();
        if let Some(buffer) = buffer {
            buffers.push(buffer);
        }
        Self {
            buffers,
            size,
            offset,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s4::io_buffer::StringIOBuffer;

    fn string_buffer(data: &str) -> Rc<StringIOBuffer> {
        Rc::new(StringIOBuffer::new(data.as_bytes().to_vec()))
    }

    /// `operator=(EntryWriteBuffer&&)`: the target takes the buffers, and the
    /// source is reset.
    fn move_assign(target: &mut EntryWriteBuffer, source: &mut EntryWriteBuffer) {
        *target = std::mem::take(source);
    }

    fn same_buffer(a: &Rc<dyn IOBuffer>, b: &Rc<StringIOBuffer>) -> bool {
        std::ptr::eq(
            Rc::as_ptr(a) as *const () as *const u8,
            Rc::as_ptr(b) as *const u8,
        )
    }

    #[test]
    fn default_constructor() {
        let buffer = EntryWriteBuffer::default();
        assert!(buffer.buffers.is_empty());
        assert_eq!(buffer.size, 0);
        assert_eq!(buffer.offset, 0);
    }

    #[test]
    fn single_buffer_constructor() {
        let data = "test data";
        let io_buffer = string_buffer(data);
        let buffer = EntryWriteBuffer::new(Some(io_buffer.clone()), data.len() as i32, 100);
        assert_eq!(buffer.buffers.len(), 1);
        assert!(same_buffer(&buffer.buffers[0], &io_buffer));
        assert_eq!(buffer.size, data.len() as i32);
        assert_eq!(buffer.offset, 100);
    }

    #[test]
    fn single_buffer_constructor_null() {
        let buffer = EntryWriteBuffer::new(None, 0, 100);
        assert!(buffer.buffers.is_empty());
        assert_eq!(buffer.size, 0);
        assert_eq!(buffer.offset, 100);
    }

    #[test]
    fn move_constructor() {
        let data = "test data";
        let io_buffer = string_buffer(data);
        let mut buffer1 = EntryWriteBuffer::new(Some(io_buffer.clone()), data.len() as i32, 100);
        let buffer2 = std::mem::take(&mut buffer1);
        assert_eq!(buffer2.buffers.len(), 1);
        assert!(same_buffer(&buffer2.buffers[0], &io_buffer));
        assert_eq!(buffer2.size, data.len() as i32);
        assert_eq!(buffer2.offset, 100);
        // The moved-from object is reset.
        assert!(buffer1.buffers.is_empty());
        assert_eq!(buffer1.size, 0);
        assert_eq!(buffer1.offset, 0);
    }

    #[test]
    fn move_assignment() {
        let data = "test data";
        let io_buffer = string_buffer(data);
        let mut buffer1 = EntryWriteBuffer::new(Some(io_buffer.clone()), data.len() as i32, 100);
        let mut buffer2 = EntryWriteBuffer::default();
        move_assign(&mut buffer2, &mut buffer1);
        assert_eq!(buffer2.buffers.len(), 1);
        assert!(same_buffer(&buffer2.buffers[0], &io_buffer));
        assert_eq!(buffer2.size, data.len() as i32);
        assert_eq!(buffer2.offset, 100);
        assert!(buffer1.buffers.is_empty());
        assert_eq!(buffer1.size, 0);
        assert_eq!(buffer1.offset, 0);
    }

    #[test]
    fn multiple_buffers() {
        let mut buffer = EntryWriteBuffer::default();
        let data1 = "data1";
        let data2 = "data2";
        let io_buffer1 = string_buffer(data1);
        let io_buffer2 = string_buffer(data2);
        buffer.buffers.push(io_buffer1.clone());
        buffer.buffers.push(io_buffer2.clone());
        buffer.size = (data1.len() + data2.len()) as i32;
        buffer.offset = 100;
        assert_eq!(buffer.buffers.len(), 2);
        assert!(same_buffer(&buffer.buffers[0], &io_buffer1));
        assert!(same_buffer(&buffer.buffers[1], &io_buffer2));
        assert_eq!(buffer.size, (data1.len() + data2.len()) as i32);
        assert_eq!(buffer.offset, 100);

        // Move construction keeps both buffers.
        let buffer2 = std::mem::take(&mut buffer);
        assert_eq!(buffer2.buffers.len(), 2);
        assert!(same_buffer(&buffer2.buffers[0], &io_buffer1));
        assert!(same_buffer(&buffer2.buffers[1], &io_buffer2));
        assert_eq!(buffer2.size, (data1.len() + data2.len()) as i32);
        assert_eq!(buffer2.offset, 100);
        assert!(buffer.buffers.is_empty());
        assert_eq!(buffer.size, 0);
        assert_eq!(buffer.offset, 0);

        // Move assignment keeps both buffers.
        let mut buffer2 = buffer2;
        let mut buffer3 = EntryWriteBuffer::default();
        move_assign(&mut buffer3, &mut buffer2);
        assert_eq!(buffer3.buffers.len(), 2);
        assert!(same_buffer(&buffer3.buffers[0], &io_buffer1));
        assert!(same_buffer(&buffer3.buffers[1], &io_buffer2));
        assert_eq!(buffer3.size, (data1.len() + data2.len()) as i32);
        assert_eq!(buffer3.offset, 100);
        assert!(buffer2.buffers.is_empty());
        assert_eq!(buffer2.size, 0);
        assert_eq!(buffer2.offset, 0);
    }
}
