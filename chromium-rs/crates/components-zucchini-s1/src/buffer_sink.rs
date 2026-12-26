// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/buffer_sink.{h,cc}`.
//!
//! `BufferSink` is a `MutableBufferView` that also keeps a write cursor. The
//! C++ class inherits from `MutableBufferView`; here it holds one.

use components_signin_s1::buffer_view::{MutableBufferView, Pod};

/// A writable view with a cursor: each write moves the start of the view past
/// the bytes written.
#[derive(Debug)]
pub struct BufferSink<'a> {
    view: MutableBufferView<'a>,
}

impl<'a> BufferSink<'a> {
    /// `BufferSink(MutableBufferView buffer)`.
    pub fn new(buffer: MutableBufferView<'a>) -> Self {
        BufferSink { view: buffer }
    }

    /// The view that is left: the bytes that have not been written yet.
    pub fn view(&self) -> &MutableBufferView<'a> {
        &self.view
    }

    /// If sufficient space is available, writes the binary representation of
    /// `value` starting at the cursor, advances the cursor beyond the written
    /// region, and returns true. Otherwise returns false.
    pub fn put_value<T: Pod>(&mut self, value: T) -> bool {
        if self.remaining() < T::SIZE {
            return false;
        }
        self.view.write(0, value);
        self.view.remove_prefix(T::SIZE);
        true
    }

    /// If sufficient space is available, writes the bytes of `range` starting at
    /// the cursor, advances the cursor beyond the written region, and returns
    /// true. Otherwise returns false.
    pub fn put_range(&mut self, range: &[u8]) -> bool {
        if self.remaining() < range.len() {
            return false;
        }
        for (i, byte) in range.iter().enumerate() {
            self.view.write(i, *byte);
        }
        self.view.remove_prefix(range.len());
        true
    }

    /// `Remaining()`: the number of bytes that can still be written.
    pub fn remaining(&self) -> usize {
        self.view.size()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const K_UNINIT: u8 = 0xFF;

    fn make_sink(buffer: &mut [u8]) -> BufferSink<'_> {
        BufferSink::new(MutableBufferView::new(buffer))
    }

    #[test]
    fn put_value() {
        let mut buffer = vec![K_UNINIT; 10];
        {
            let mut sink = make_sink(&mut buffer);
            assert_eq!(10, sink.remaining());

            assert!(sink.put_value(0x7654_3210_u32));
            assert_eq!(6, sink.remaining());

            assert!(sink.put_value(0xFEDC_BA98_u32));
            assert_eq!(2, sink.remaining());

            assert!(!sink.put_value(0x00_u32));
            assert_eq!(2, sink.remaining());

            assert!(sink.put_value(0x0010_u16));
            assert_eq!(0, sink.remaining());
        }
        // Assuming little-endian architecture.
        assert_eq!(
            vec![0x10, 0x32, 0x54, 0x76, 0x98, 0xBA, 0xDC, 0xFE, 0x10, 0x00],
            buffer
        );
    }

    #[test]
    fn put_value_unaligned() {
        let mut buffer = vec![K_UNINIT; 10];
        let mut sink = make_sink(&mut buffer);
        assert_eq!(10, sink.remaining());

        assert!(sink.put_value(0x10_u8));
        assert_eq!(9, sink.remaining());

        assert!(sink.put_value(0x5432_u16));
        assert_eq!(7, sink.remaining());

        assert!(sink.put_value(0xDCBA_9876_u32));
        assert_eq!(3, sink.remaining());
    }

    #[test]
    fn put_range() {
        let range: Vec<u8> = vec![
            0x10, 0x32, 0x54, 0x76, 0x98, 0xBA, 0xDC, 0xFE, 0x10, 0x00, 0x42,
        ];
        let mut buffer = vec![K_UNINIT; 10];
        {
            let mut sink = make_sink(&mut buffer);
            assert_eq!(10, sink.remaining());
            assert!(!sink.put_range(&range));
            assert_eq!(10, sink.remaining());

            assert!(sink.put_range(&range[..8]));
            assert_eq!(2, sink.remaining());

            assert!(!sink.put_range(&range[..4]));
            assert_eq!(2, sink.remaining());
        }

        // The range that does not fit is not written.
        assert_eq!(
            vec![0x10, 0x32, 0x54, 0x76, 0x98, 0xBA, 0xDC, 0xFE, K_UNINIT, K_UNINIT],
            buffer
        );
    }
}
