// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Base of all box writers, after `media/muxers/mp4_box_writer.cc`.
//!
//! A box writer owns its child box writers. Writing a box writes its header,
//! then its children, then the end of the box.

use crate::box_byte_stream::{BoxByteStream, BoxError};
use crate::mp4_muxer_context::Mp4MuxerContext;

/// Shared state of every box writer: the context and the child writers.
pub struct BoxWriterBase<'a> {
    context: &'a Mp4MuxerContext,
    child_boxes: Vec<Box<dyn Mp4BoxWriter + 'a>>,
}

impl<'a> BoxWriterBase<'a> {
    pub fn new(context: &'a Mp4MuxerContext) -> Self {
        Self {
            context,
            child_boxes: Vec::new(),
        }
    }

    /// Adds a child box. Children are written in the order they are added.
    pub fn add_child_box(&mut self, child: Box<dyn Mp4BoxWriter + 'a>) {
        self.child_boxes.push(child);
    }

    /// Returns the muxer context.
    pub fn context(&self) -> &'a Mp4MuxerContext {
        self.context
    }
}

/// A box writer. Implementors write their own box in `write` and call
/// `write_children` for the children.
pub trait Mp4BoxWriter {
    /// Returns the shared state of the writer.
    fn base(&self) -> &BoxWriterBase<'_>;

    /// Writes the box and its children into `writer`.
    fn write(&self, writer: &mut BoxByteStream) -> Result<(), BoxError>;

    /// Writes all child boxes, in order.
    fn write_children(&self, writer: &mut BoxByteStream) -> Result<(), BoxError> {
        for child in &self.base().child_boxes {
            child.write(writer)?;
        }
        Ok(())
    }

    /// Writes into `writer`, then passes the bytes to the context. The writer
    /// must not have an open box. Returns the number of bytes written.
    fn write_and_flush_with(&self, writer: &mut BoxByteStream) -> Result<usize, BoxError> {
        self.write(writer)?;
        let buffer = writer.flush();
        self.base().context().write_data(&buffer);
        Ok(buffer.len())
    }

    /// Writes the box with a new stream and passes the bytes to the context.
    /// Returns the number of bytes written.
    fn write_and_flush(&self) -> Result<usize, BoxError> {
        let mut writer = BoxByteStream::new();
        self.write_and_flush_with(&mut writer)
    }
}
