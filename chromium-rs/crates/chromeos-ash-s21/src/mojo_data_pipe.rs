// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/cpp/system/data_pipe.h`:
//! the producer and consumer handles of a data pipe, and `CreateDataPipe`.
//!
//! The Mojo calls are the trait [`MojoDataPipeSystem`] of `chromeos_ash_s1`.
//!
//! `BeginWriteData` and `BeginReadData` return a span of the pipe's own buffer
//! in C++. That trait gives only the size of the buffer, so those two are not
//! ported. `DiscardData` is ported with scratch buffers, see
//! [`DataPipeConsumerHandle::discard_data`].

use std::mem::size_of;

use chromeos_ash_s1::mojo_data_pipe::{
    MojoCreateDataPipeOptions, MojoDataPipeSystem, MojoEndReadDataOptions, MojoEndWriteDataOptions,
    MojoReadDataFlags, MojoReadDataOptions, MojoWriteDataFlags, MojoWriteDataOptions,
    MOJO_LEGACY_CREATE_DATA_PIPE_FLAG_NONE, MOJO_LEGACY_READ_DATA_FLAG_DISCARD,
    MOJO_LEGACY_WRITE_DATA_FLAG_ALL_OR_NONE,
};
use chromeos_ash_s1::mojo_types::{
    MojoHandle, MojoResult, MOJO_LEGACY_RESULT_INVALID_ARGUMENT, MOJO_LEGACY_RESULT_OK,
};
use chromeos_ash_s7::handle::{Handle, HandleLike, ScopedHandleBase};

/// Largest scratch buffer that `discard_data` passes to one read call.
const DISCARD_CHUNK_BYTES: usize = 4096;

/// `DataPipeProducerHandle`: the writing end of a data pipe.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DataPipeProducerHandle(Handle);

/// `DataPipeConsumerHandle`: the reading end of a data pipe.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DataPipeConsumerHandle(Handle);

/// `ScopedDataPipeProducerHandle`.
pub type ScopedDataPipeProducerHandle = ScopedHandleBase<DataPipeProducerHandle>;
/// `ScopedDataPipeConsumerHandle`.
pub type ScopedDataPipeConsumerHandle = ScopedHandleBase<DataPipeConsumerHandle>;

impl HandleLike for DataPipeProducerHandle {
    fn from_value(value: MojoHandle) -> Self {
        DataPipeProducerHandle(Handle::new(value))
    }

    fn value(&self) -> MojoHandle {
        self.0.value()
    }
}

impl HandleLike for DataPipeConsumerHandle {
    fn from_value(value: MojoHandle) -> Self {
        DataPipeConsumerHandle(Handle::new(value))
    }

    fn value(&self) -> MojoHandle {
        self.0.value()
    }
}

impl DataPipeProducerHandle {
    /// `DataPipeProducerHandle(MojoHandle value)`.
    pub fn new(value: MojoHandle) -> Self {
        Self::from_value(value)
    }

    /// `WriteData`. Writes to the data pipe. Returns the result and the number
    /// of bytes that were written from the beginning of `data`.
    ///
    /// `data` bigger than 2^32 bytes is cut to 2^32 - 1 bytes, which the C layer
    /// then reports as written or refused.
    pub fn write_data(
        &self,
        system: &dyn MojoDataPipeSystem,
        data: &[u8],
        flags: MojoWriteDataFlags,
    ) -> (MojoResult, usize) {
        let options = MojoWriteDataOptions {
            struct_size: size_of::<MojoWriteDataOptions>() as u32,
            flags,
        };
        // The C layer takes uint32_t, so the count saturates at u32::MAX.
        let num_bytes_u32 = u32::try_from(data.len()).unwrap_or(u32::MAX);
        let elements = &data[..num_bytes_u32 as usize];
        let (result, bytes_written) = system.write_data(self.value(), elements, Some(&options));
        (result, bytes_written as usize)
    }

    /// `WriteAllData`: writes all of `data` or nothing.
    pub fn write_all_data(&self, system: &dyn MojoDataPipeSystem, data: &[u8]) -> MojoResult {
        // Ok to ignore the count: ALL_OR_NONE gives OK only when all bytes are written.
        self.write_data(system, data, MOJO_LEGACY_WRITE_DATA_FLAG_ALL_OR_NONE)
            .0
    }

    /// `EndWriteData`. Completes a two-phase write.
    pub fn end_write_data(
        &self,
        system: &dyn MojoDataPipeSystem,
        num_bytes_written: usize,
    ) -> MojoResult {
        let Ok(num_bytes_written) = u32::try_from(num_bytes_written) else {
            return MOJO_LEGACY_RESULT_INVALID_ARGUMENT;
        };
        let options: Option<&MojoEndWriteDataOptions> = None;
        system.end_write_data(self.value(), num_bytes_written, options)
    }
}

impl DataPipeConsumerHandle {
    /// `DataPipeConsumerHandle(MojoHandle value)`.
    pub fn new(value: MojoHandle) -> Self {
        Self::from_value(value)
    }

    /// `ReadData`. Reads from the data pipe into `buffer`. Returns the result
    /// and the number of bytes read at the beginning of `buffer`.
    pub fn read_data(
        &self,
        system: &dyn MojoDataPipeSystem,
        flags: MojoReadDataFlags,
        buffer: &mut [u8],
    ) -> (MojoResult, usize) {
        let options = MojoReadDataOptions {
            struct_size: size_of::<MojoReadDataOptions>() as u32,
            flags,
        };
        // The C layer takes uint32_t, so the count saturates at u32::MAX. It is
        // an upper bound on the read.
        let num_bytes_u32 = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let elements = &mut buffer[..num_bytes_u32 as usize];
        let (result, bytes_read) = system.read_data(self.value(), Some(&options), elements);
        (result, bytes_read as usize)
    }

    /// `DiscardData`. Discards up to `bytes_to_discard` bytes from the pipe.
    /// Returns the result and the number of bytes discarded.
    ///
    /// C++ makes one `MojoReadData` call with `MOJO_LEGACY_READ_DATA_FLAG_DISCARD`
    /// and a null buffer. The trait takes the bound from the length of the
    /// buffer, so this port passes scratch buffers of at most
    /// `DISCARD_CHUNK_BYTES` bytes and repeats the call until the bound is
    /// reached or the pipe has no more data. The scratch bytes are never read.
    /// A failure after some bytes were discarded is reported as OK with the
    /// count so far, as the single C call would have done.
    pub fn discard_data(
        &self,
        system: &dyn MojoDataPipeSystem,
        bytes_to_discard: usize,
    ) -> (MojoResult, usize) {
        let options = MojoReadDataOptions {
            struct_size: size_of::<MojoReadDataOptions>() as u32,
            flags: MOJO_LEGACY_READ_DATA_FLAG_DISCARD,
        };
        // The C layer takes uint32_t, so the count saturates at u32::MAX.
        let limit = u32::try_from(bytes_to_discard).unwrap_or(u32::MAX) as usize;
        let mut scratch = [0u8; DISCARD_CHUNK_BYTES];
        let mut total = 0usize;
        loop {
            let want = limit.saturating_sub(total).min(DISCARD_CHUNK_BYTES);
            let (result, count) =
                system.read_data(self.value(), Some(&options), &mut scratch[..want]);
            let count = (count as usize).min(want);
            if result != MOJO_LEGACY_RESULT_OK {
                return if total == 0 {
                    (result, 0)
                } else {
                    (MOJO_LEGACY_RESULT_OK, total)
                };
            }
            total += count;
            if total >= limit || count < want {
                return (MOJO_LEGACY_RESULT_OK, total);
            }
        }
    }

    /// `EndReadData`. Completes a two-phase read.
    pub fn end_read_data(
        &self,
        system: &dyn MojoDataPipeSystem,
        num_bytes_read: usize,
    ) -> MojoResult {
        let Ok(num_bytes_read) = u32::try_from(num_bytes_read) else {
            return MOJO_LEGACY_RESULT_INVALID_ARGUMENT;
        };
        let options: Option<&MojoEndReadDataOptions> = None;
        system.end_read_data(self.value(), num_bytes_read, options)
    }
}

/// `CreateDataPipe(const MojoCreateDataPipeOptions*, ...)`. Both handles are
/// reset even when the call fails, as in C++, so that a stale handle is not
/// used. `options` is `None` when the C++ passes null.
pub fn create_data_pipe(
    system: &dyn MojoDataPipeSystem,
    options: Option<&MojoCreateDataPipeOptions>,
    data_pipe_producer: &mut ScopedDataPipeProducerHandle,
    data_pipe_consumer: &mut ScopedDataPipeConsumerHandle,
) -> MojoResult {
    let (result, producer, consumer) = system.create_data_pipe(options);
    // Reset even on failure (reduces the chances that a "stale"/incorrect handle
    // will be used).
    data_pipe_producer.reset(Some(DataPipeProducerHandle::new(producer)));
    data_pipe_consumer.reset(Some(DataPipeConsumerHandle::new(consumer)));
    result
}

/// `CreateDataPipe(uint32_t capacity_num_bytes, ...)`: one-byte elements, no
/// flags.
pub fn create_data_pipe_with_capacity(
    system: &dyn MojoDataPipeSystem,
    capacity_num_bytes: u32,
    data_pipe_producer: &mut ScopedDataPipeProducerHandle,
    data_pipe_consumer: &mut ScopedDataPipeConsumerHandle,
) -> MojoResult {
    let options = MojoCreateDataPipeOptions {
        struct_size: size_of::<MojoCreateDataPipeOptions>() as u32,
        flags: MOJO_LEGACY_CREATE_DATA_PIPE_FLAG_NONE,
        element_num_bytes: 1,
        capacity_num_bytes,
    };
    create_data_pipe(
        system,
        Some(&options),
        data_pipe_producer,
        data_pipe_consumer,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    use chromeos_ash_s1::mojo_data_pipe::MOJO_LEGACY_READ_DATA_FLAG_NONE;
    use std::sync::Mutex;

    use chromeos_ash_s1::mojo_data_pipe::{
        MojoBeginReadDataOptions, MojoBeginWriteDataOptions, MojoEndReadDataOptions,
    };
    use chromeos_ash_s1::mojo_types::{MOJO_LEGACY_RESULT_OK, MOJO_LEGACY_RESULT_SHOULD_WAIT};

    const PRODUCER: MojoHandle = 10;
    const CONSUMER: MojoHandle = 11;

    /// An in-memory pipe with room for `capacity` bytes. It records the options
    /// of the create call.
    struct FakePipe {
        capacity: usize,
        bytes: Mutex<VecDeque<u8>>,
        created_with: Mutex<Option<(u32, u32)>>,
    }

    impl FakePipe {
        fn new(capacity: usize) -> Self {
            Self {
                capacity,
                bytes: Mutex::new(VecDeque::new()),
                created_with: Mutex::new(None),
            }
        }

        fn buffered(&self) -> usize {
            self.bytes.lock().map(|bytes| bytes.len()).unwrap_or(0)
        }

        /// Puts `data` into the pipe, as a producer would, up to the capacity.
        fn write_data_for_test(&self, data: &[u8]) {
            if let Ok(mut bytes) = self.bytes.lock() {
                let free = self.capacity - bytes.len();
                bytes.extend(data[..data.len().min(free)].iter().copied());
            }
        }
    }

    impl MojoDataPipeSystem for FakePipe {
        fn create_data_pipe(
            &self,
            options: Option<&MojoCreateDataPipeOptions>,
        ) -> (MojoResult, MojoHandle, MojoHandle) {
            if let Some(options) = options {
                if let Ok(mut created) = self.created_with.lock() {
                    *created = Some((options.element_num_bytes, options.capacity_num_bytes));
                }
            }
            (MOJO_LEGACY_RESULT_OK, PRODUCER, CONSUMER)
        }

        fn write_data(
            &self,
            _producer: MojoHandle,
            elements: &[u8],
            options: Option<&MojoWriteDataOptions>,
        ) -> (MojoResult, u32) {
            let all_or_none = options
                .map(|o| o.flags & MOJO_LEGACY_WRITE_DATA_FLAG_ALL_OR_NONE != 0)
                .unwrap_or(false);
            let Ok(mut bytes) = self.bytes.lock() else {
                return (MOJO_LEGACY_RESULT_SHOULD_WAIT, 0);
            };
            let free = self.capacity - bytes.len();
            if free == 0 {
                return (MOJO_LEGACY_RESULT_SHOULD_WAIT, 0);
            }
            if all_or_none && elements.len() > free {
                return (MOJO_LEGACY_RESULT_SHOULD_WAIT, 0);
            }
            let n = elements.len().min(free);
            bytes.extend(elements[..n].iter().copied());
            (MOJO_LEGACY_RESULT_OK, n as u32)
        }

        fn begin_write_data(
            &self,
            _producer: MojoHandle,
            _options: Option<&MojoBeginWriteDataOptions>,
        ) -> (MojoResult, u32) {
            (MOJO_LEGACY_RESULT_INVALID_ARGUMENT, 0)
        }

        fn end_write_data(
            &self,
            _producer: MojoHandle,
            _num_bytes_written: u32,
            _options: Option<&MojoEndWriteDataOptions>,
        ) -> MojoResult {
            MOJO_LEGACY_RESULT_OK
        }

        fn read_data(
            &self,
            _consumer: MojoHandle,
            _options: Option<&MojoReadDataOptions>,
            elements: &mut [u8],
        ) -> (MojoResult, u32) {
            let Ok(mut bytes) = self.bytes.lock() else {
                return (MOJO_LEGACY_RESULT_SHOULD_WAIT, 0);
            };
            if bytes.is_empty() {
                return (MOJO_LEGACY_RESULT_SHOULD_WAIT, 0);
            }
            let n = elements.len().min(bytes.len());
            for (slot, byte) in elements.iter_mut().zip(bytes.drain(..n)) {
                *slot = byte;
            }
            (MOJO_LEGACY_RESULT_OK, n as u32)
        }

        fn begin_read_data(
            &self,
            _consumer: MojoHandle,
            _options: Option<&MojoBeginReadDataOptions>,
        ) -> (MojoResult, u32) {
            (MOJO_LEGACY_RESULT_INVALID_ARGUMENT, 0)
        }

        fn end_read_data(
            &self,
            _consumer: MojoHandle,
            _num_bytes_read: u32,
            _options: Option<&MojoEndReadDataOptions>,
        ) -> MojoResult {
            MOJO_LEGACY_RESULT_OK
        }
    }

    fn pipe_handles() -> (ScopedDataPipeProducerHandle, ScopedDataPipeConsumerHandle) {
        (
            ScopedDataPipeProducerHandle::default(),
            ScopedDataPipeConsumerHandle::default(),
        )
    }

    #[test]
    fn create_with_capacity_uses_one_byte_elements_and_sets_handles() {
        let system = FakePipe::new(8);
        let (mut producer, mut consumer) = pipe_handles();
        let result = create_data_pipe_with_capacity(&system, 8, &mut producer, &mut consumer);
        assert_eq!(result, MOJO_LEGACY_RESULT_OK);
        assert_eq!(producer.get().value(), PRODUCER);
        assert_eq!(consumer.get().value(), CONSUMER);
        assert_eq!(
            *system
                .created_with
                .lock()
                .unwrap_or_else(|p| p.into_inner()),
            Some((1, 8))
        );
    }

    #[test]
    fn write_all_then_read_round_trips_the_bytes() {
        let system = FakePipe::new(8);
        let (mut producer, mut consumer) = pipe_handles();
        create_data_pipe_with_capacity(&system, 8, &mut producer, &mut consumer);
        assert_eq!(
            producer.get().write_all_data(&system, b"hello"),
            MOJO_LEGACY_RESULT_OK
        );
        let mut buffer = [0u8; 8];
        let (result, read) =
            consumer
                .get()
                .read_data(&system, MOJO_LEGACY_READ_DATA_FLAG_NONE, &mut buffer);
        assert_eq!(result, MOJO_LEGACY_RESULT_OK);
        assert_eq!(read, 5);
        assert_eq!(&buffer[..read], b"hello");
        assert_eq!(system.buffered(), 0);
    }

    #[test]
    fn write_all_too_big_writes_nothing() {
        let system = FakePipe::new(8);
        let (mut producer, _consumer) = pipe_handles();
        producer.reset(Some(DataPipeProducerHandle::new(PRODUCER)));
        assert_ne!(
            producer.get().write_all_data(&system, &[1u8; 9]),
            MOJO_LEGACY_RESULT_OK
        );
        assert_eq!(system.buffered(), 0);
    }

    #[test]
    fn write_data_reports_the_bytes_written() {
        let system = FakePipe::new(8);
        let producer = DataPipeProducerHandle::new(PRODUCER);
        let (result, written) = producer.write_data(
            &system,
            &[7u8; 10],
            chromeos_ash_s1::mojo_data_pipe::MOJO_LEGACY_WRITE_DATA_FLAG_NONE,
        );
        assert_eq!(result, MOJO_LEGACY_RESULT_OK);
        assert_eq!(written, 8);
        assert_eq!(system.buffered(), 8);
    }

    #[test]
    fn end_write_data_rejects_counts_over_uint32() {
        let producer = DataPipeProducerHandle::new(PRODUCER);
        let system = FakePipe::new(8);
        #[cfg(target_pointer_width = "64")]
        assert_eq!(
            producer.end_write_data(&system, u32::MAX as usize + 1),
            MOJO_LEGACY_RESULT_INVALID_ARGUMENT
        );
        assert_eq!(producer.end_write_data(&system, 4), MOJO_LEGACY_RESULT_OK);
    }

    #[test]
    fn discard_removes_the_requested_bytes() {
        let system = FakePipe::new(8);
        let (mut producer, mut consumer) = pipe_handles();
        create_data_pipe_with_capacity(&system, 8, &mut producer, &mut consumer);
        assert_eq!(
            producer.get().write_all_data(&system, b"hello"),
            MOJO_LEGACY_RESULT_OK
        );
        assert_eq!(
            consumer.get().discard_data(&system, 2),
            (MOJO_LEGACY_RESULT_OK, 2)
        );
        let mut buffer = [0u8; 8];
        let (result, read) =
            consumer
                .get()
                .read_data(&system, MOJO_LEGACY_READ_DATA_FLAG_NONE, &mut buffer);
        assert_eq!(result, MOJO_LEGACY_RESULT_OK);
        assert_eq!(&buffer[..read], b"llo");
    }

    #[test]
    fn discard_more_than_buffered_discards_what_there_is() {
        let system = FakePipe::new(8);
        let consumer = DataPipeConsumerHandle::new(CONSUMER);
        system.write_data_for_test(b"abc");
        assert_eq!(
            consumer.discard_data(&system, 10),
            (MOJO_LEGACY_RESULT_OK, 3)
        );
        assert_eq!(system.buffered(), 0);
    }

    #[test]
    fn discard_from_empty_pipe_reports_should_wait() {
        let system = FakePipe::new(8);
        let consumer = DataPipeConsumerHandle::new(CONSUMER);
        assert_eq!(
            consumer.discard_data(&system, 4),
            (MOJO_LEGACY_RESULT_SHOULD_WAIT, 0)
        );
    }

    #[test]
    fn discard_zero_bytes_makes_no_change() {
        let system = FakePipe::new(8);
        let consumer = DataPipeConsumerHandle::new(CONSUMER);
        system.write_data_for_test(b"ab");
        assert_eq!(
            consumer.discard_data(&system, 0),
            (MOJO_LEGACY_RESULT_OK, 0)
        );
        assert_eq!(system.buffered(), 2);
    }

    #[test]
    fn discard_larger_than_one_scratch_buffer_discards_all_of_it() {
        let capacity = DISCARD_CHUNK_BYTES * 3;
        let system = FakePipe::new(capacity);
        let consumer = DataPipeConsumerHandle::new(CONSUMER);
        let data = vec![9u8; DISCARD_CHUNK_BYTES * 2 + 17];
        system.write_data_for_test(&data);
        assert_eq!(
            consumer.discard_data(&system, data.len()),
            (MOJO_LEGACY_RESULT_OK, data.len())
        );
        assert_eq!(system.buffered(), 0);
    }

    #[test]
    fn discard_stops_at_the_requested_count_across_chunks() {
        let system = FakePipe::new(DISCARD_CHUNK_BYTES * 3);
        let consumer = DataPipeConsumerHandle::new(CONSUMER);
        let data = vec![5u8; DISCARD_CHUNK_BYTES * 2];
        system.write_data_for_test(&data);
        let request = DISCARD_CHUNK_BYTES + 100;
        assert_eq!(
            consumer.discard_data(&system, request),
            (MOJO_LEGACY_RESULT_OK, request)
        );
        assert_eq!(system.buffered(), data.len() - request);
    }

    #[test]
    fn end_read_data_rejects_counts_over_uint32() {
        let consumer = DataPipeConsumerHandle::new(CONSUMER);
        let system = FakePipe::new(8);
        #[cfg(target_pointer_width = "64")]
        assert_eq!(
            consumer.end_read_data(&system, u32::MAX as usize + 1),
            MOJO_LEGACY_RESULT_INVALID_ARGUMENT
        );
        assert_eq!(consumer.end_read_data(&system, 0), MOJO_LEGACY_RESULT_OK);
    }
}
