// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! FIFO buffers backed by Mojo data pipes. Ports `remoting/base/ipc_fifo_buffer.{h,cc}`.

use chromium_mojom::bindings::{data_pipe, DataPipeConsumer, DataPipeError, DataPipeProducer};

/// Largest amount that `skip` and `clear` read at a time.
const DISCARD_CHUNK_SIZE: usize = 4096;

/// The writing end of a FIFO buffer over a data pipe. The writes are not ported
/// yet; see `missing` in PORTED.tsv.
pub struct IpcFifoBufferWriter {
    producer_handle: Option<DataPipeProducer>,
}

impl IpcFifoBufferWriter {
    /// Wraps a producer handle.
    pub fn new(producer_handle: DataPipeProducer) -> Self {
        Self {
            producer_handle: Some(producer_handle),
        }
    }

    /// Takes the producer handle out. Returns `None` if it was already taken.
    pub fn take_producer_handle(&mut self) -> Option<DataPipeProducer> {
        self.producer_handle.take()
    }
}

/// The reading end of a FIFO buffer over a data pipe.
pub struct IpcFifoBufferReader {
    consumer_handle: Option<DataPipeConsumer>,
}

impl IpcFifoBufferReader {
    /// Wraps a consumer handle.
    pub fn new(consumer_handle: DataPipeConsumer) -> Self {
        Self {
            consumer_handle: Some(consumer_handle),
        }
    }

    /// Takes the consumer handle out. Returns `None` if it was already taken.
    pub fn take_consumer_handle(&mut self) -> Option<DataPipeConsumer> {
        self.consumer_handle.take()
    }

    /// Discards up to `bytes` bytes. Returns `None` if the pipe is closed and
    /// nothing was discarded.
    fn discard(&mut self, bytes: usize) -> Option<usize> {
        let consumer = self.consumer_handle.as_ref()?;
        let mut discarded = 0usize;
        while discarded < bytes {
            let wanted = (bytes - discarded).min(DISCARD_CHUNK_SIZE);
            match consumer.read(wanted) {
                Ok(data) if data.is_empty() => break,
                Ok(data) => discarded += data.len(),
                Err(DataPipeError::ShouldWait) => break,
                Err(DataPipeError::Closed) => {
                    if discarded == 0 {
                        return None;
                    }
                    break;
                }
            }
        }
        Some(discarded)
    }

    /// Reads up to `destination.len()` bytes. Returns `None` if the pipe is closed.
    pub fn read(&mut self, destination: &mut [u8]) -> Option<usize> {
        if destination.is_empty() {
            return Some(0);
        }
        let consumer = self.consumer_handle.as_ref()?;
        match consumer.read(destination.len()) {
            Ok(data) => {
                let len = data.len();
                destination.get_mut(..len)?.copy_from_slice(&data);
                Some(len)
            }
            Err(DataPipeError::ShouldWait) => Some(0),
            Err(DataPipeError::Closed) => None,
        }
    }

    /// Discards up to `bytes` bytes. Returns `None` if the pipe is closed.
    pub fn skip(&mut self, bytes: usize) -> Option<usize> {
        if bytes == 0 {
            return Some(0);
        }
        self.discard(bytes)
    }

    /// Discards everything in the pipe that can be read now.
    pub fn clear(&mut self) {
        // The result is ignored, as in C++.
        let _ = self.discard(usize::MAX);
    }
}

/// Creates a Mojo-backed FIFO buffer pair with `capacity` bytes. The pipe
/// stand-in in chromium-mojom never fails to be created, so this always
/// returns `Some`.
pub fn create_ipc_fifo_buffer(
    capacity: usize,
) -> Option<(IpcFifoBufferWriter, IpcFifoBufferReader)> {
    let (producer, consumer) = data_pipe(capacity);
    Some((
        IpcFifoBufferWriter::new(producer),
        IpcFifoBufferReader::new(consumer),
    ))
}
