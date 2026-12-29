// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/common_decoder_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chrome_services_s2::gpu::command_buffer::service::decoder_client::DecoderClient;
use gpu_command_buffer_s1::buffer::{make_memory_buffer, Buffer};
use gpu_command_buffer_s1::cmd_buffer_common::cmd::CommandId;
use gpu_command_buffer_s1::command_buffer::State;
use gpu_command_buffer_s1::constants::error::Error;
use gpu_command_buffer_s9::gpu::command_buffer::service::command_buffer_service::CommandBufferServiceBase;

use super::{Bucket, CommonDecoder, NoHooks};

/// `FakeCommandBufferServiceBase`: the service with its transfer buffers.
struct FakeService {
    state: State,
    transfer_buffers: Vec<(i32, Rc<Buffer>)>,
}

impl FakeService {
    /// `CreateTransferBufferHelper(size, &id)`. The ids start at 1, since 0 is
    /// not a valid id.
    fn create_transfer_buffer(&mut self, size: u32) -> i32 {
        let id = i32::try_from(self.transfer_buffers.len() + 1).unwrap_or(i32::MAX);
        self.transfer_buffers
            .push((id, make_memory_buffer(size, 4)));
        id
    }
}

impl CommandBufferServiceBase for FakeService {
    fn get_state(&mut self) -> State {
        self.state.clone()
    }

    fn set_release_count(&mut self, release_count: u64) {
        self.state.release_count = release_count;
    }

    fn get_transfer_buffer(&mut self, id: i32) -> Option<Rc<Buffer>> {
        self.transfer_buffers
            .iter()
            .find(|(buffer_id, _)| *buffer_id == id)
            .map(|(_, buffer)| Rc::clone(buffer))
    }

    fn set_token(&mut self, token: i32) {
        self.state.token = token;
    }

    fn set_parse_error(&mut self, error: Error) {
        if self.state.error == Error::NoError {
            self.state.error = error;
        }
    }

    fn set_context_lost_reason(
        &mut self,
        reason: gpu_command_buffer_s1::constants::error::ContextLostReason,
    ) {
        self.state.context_lost_reason = reason;
    }
}

/// `FakeDecoderClient`: records the fence sync releases.
#[derive(Default)]
struct FakeDecoderClient {
    last_fence_release: Cell<u64>,
    fence_release_count: Cell<u32>,
}

impl DecoderClient for FakeDecoderClient {
    fn on_console_message(&self, _id: i32, _message: &[u8]) {}

    fn cache_blob(
        &self,
        _cache_type: chrome_services_s2::gpu::ipc::common::gpu_disk_cache_type::GpuDiskCacheType,
        _key: &[u8],
        _blob: &[u8],
    ) {
    }

    fn on_fence_sync_release(&self, release: u64) {
        self.last_fence_release.set(release);
        self.fence_release_count
            .set(self.fence_release_count.get() + 1);
    }

    fn on_deschedule_until_finished(&self) {}

    fn on_reschedule_after_finished(&self) {}

    fn schedule_gr_context_cleanup(&self) {}

    fn handle_return_data(&self, _data: &[u8]) {}
}

/// The bytes of `words`, as the command buffer holds them.
fn word_bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// The words that hold `bytes`, padded with zeros to a whole word.
fn bytes_to_words(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks(4)
        .map(|chunk| {
            let mut padded = [0u8; 4];
            padded[..chunk.len()].copy_from_slice(chunk);
            u32::from_le_bytes(padded)
        })
        .collect()
}

struct CommonDecoderTest {
    service: Rc<RefCell<FakeService>>,
    client: Rc<FakeDecoderClient>,
    decoder: CommonDecoder<NoHooks>,
    valid_shm_id: i32,
}

const BUFFER_SIZE: u32 = 1024;
const INVALID_SHM_ID: u32 = u32::MAX;

impl CommonDecoderTest {
    fn new() -> Self {
        let service = Rc::new(RefCell::new(FakeService {
            state: State::default(),
            transfer_buffers: Vec::new(),
        }));
        let client = Rc::new(FakeDecoderClient::default());
        let valid_shm_id = service.borrow_mut().create_transfer_buffer(BUFFER_SIZE);
        let decoder = CommonDecoder::new(
            Rc::clone(&client) as Rc<dyn DecoderClient>,
            Rc::clone(&service) as Rc<RefCell<dyn CommandBufferServiceBase>>,
        );
        Self {
            service,
            client,
            decoder,
            valid_shm_id,
        }
    }

    /// Runs the command `command` with the words `words`, the header first.
    fn execute(&mut self, command: CommandId, words: &[u32]) -> Error {
        let arg_count = u32::try_from(words.len() - 1).unwrap_or(u32::MAX);
        self.decoder
            .do_common_command(command as u32, arg_count, &word_bytes(words))
    }

    /// The shared memory buffer with the valid id.
    fn shm(&self) -> Rc<Buffer> {
        self.decoder
            .get_shared_memory_buffer(self.valid_shm_id as u32)
            .expect("the valid buffer exists")
    }

    fn write_shm(&self, offset: u32, data: &[u8]) {
        assert!(self.shm().write_bytes(offset, data));
    }

    fn read_shm(&self, offset: u32, len: u32) -> Vec<u8> {
        self.shm().read_bytes(offset, len).unwrap_or_default()
    }

    fn set_bucket_size(&mut self, bucket_id: u32, size: u32) -> Error {
        self.execute(CommandId::SetBucketSize, &[0, bucket_id, size])
    }

    fn set_bucket_data(
        &mut self,
        bucket_id: u32,
        offset: u32,
        size: u32,
        shm_id: u32,
        shm_offset: u32,
    ) -> Error {
        self.execute(
            CommandId::SetBucketData,
            &[0, bucket_id, offset, size, shm_id, shm_offset],
        )
    }

    /// `SetBucketDataImmediate`: `data` follows the struct in the command.
    fn set_bucket_data_immediate(
        &mut self,
        bucket_id: u32,
        offset: u32,
        size: u32,
        data: &[u8],
    ) -> Error {
        let mut words = vec![0, bucket_id, offset, size];
        words.extend(bytes_to_words(data));
        self.execute(CommandId::SetBucketDataImmediate, &words)
    }
}

#[test]
fn bucket_basic() {
    let bucket = Bucket::new();
    assert_eq!(bucket.size(), 0);
    assert!(bucket.get_data_as_byte_span(0, 0).is_empty());
}

#[test]
fn bucket_size() {
    let mut bucket = Bucket::new();
    bucket.set_size(24);
    assert_eq!(bucket.size(), 24);
    bucket.set_size(12);
    assert_eq!(bucket.size(), 12);
}

#[test]
fn bucket_get_data_as_byte_span() {
    let mut bucket = Bucket::new();
    bucket.set_size(24);
    // In-range requests return a span of exactly the requested size.
    assert_eq!(bucket.get_data_as_byte_span(0, 24).len(), 24);
    assert_eq!(bucket.get_data_as_byte_span(16, 8).len(), 8);
    // A zero-sized request yields an empty span, which is the same as an
    // out-of-range request.
    assert!(bucket.get_data_as_byte_span(0, 0).is_empty());
    assert!(bucket.get_data_as_byte_span(24, 0).is_empty());
    // Out-of-range requests return an empty span.
    assert!(bucket.get_data_as_byte_span(25, 0).is_empty());
    assert!(bucket.get_data_as_byte_span(0, 25).is_empty());
    assert!(bucket.get_data_as_byte_span(16, 9).is_empty());
    // Requests whose offset + size overflows are rejected as well.
    let max = usize::MAX;
    assert!(bucket.get_data_as_byte_span(1, max).is_empty());
    assert!(bucket.get_data_as_byte_span(max, 1).is_empty());
    assert!(bucket.get_data_as_byte_span(max, max).is_empty());
    bucket.set_size(23);
    assert!(bucket.get_data_as_byte_span(0, 24).is_empty());
}

#[test]
fn bucket_set_data() {
    let mut bucket = Bucket::new();
    let data = b"testing\0";
    bucket.set_size(10);
    assert!(bucket.set_data(data, 0));
    assert_eq!(bucket.get_data_as_byte_span(0, data.len()), data);
    assert!(bucket.set_data(data, 2));
    assert_eq!(bucket.get_data_as_byte_span(2, data.len()), data);
    let too_large = [0u8; 11];
    assert!(!bucket.set_data(&too_large, 0));
    assert!(!bucket.set_data(data, 5));
}

#[test]
fn do_common_command_invalid_command() {
    let mut test = CommonDecoderTest::new();
    assert_eq!(
        test.decoder.do_common_command(999999, 0, &[]),
        Error::UnknownCommand
    );
}

#[test]
fn handle_noop() {
    let mut test = CommonDecoderTest::new();
    // A Noop skips its immediate data, which is 5 entries here.
    let mut words = vec![0];
    words.extend([0u32; 5]);
    assert_eq!(test.execute(CommandId::Noop, &words), Error::NoError);
    assert_eq!(test.execute(CommandId::Noop, &[0, 0]), Error::NoError);
}

#[test]
fn set_token() {
    let mut test = CommonDecoderTest::new();
    let token_id: u32 = 123;
    test.service.borrow_mut().state.token = 0;
    assert_eq!(
        test.execute(CommandId::SetToken, &[0, token_id]),
        Error::NoError
    );
    assert_eq!(test.service.borrow_mut().get_state().token, 123);
}

#[test]
fn set_bucket_size() {
    let mut test = CommonDecoderTest::new();
    let bucket_id = 123;
    let bucket_length1 = 1234;
    let bucket_length2 = 78;
    // Check the bucket does not exist.
    assert!(test.decoder.get_bucket(bucket_id).is_none());
    // Check we can create one.
    assert_eq!(
        test.set_bucket_size(bucket_id, bucket_length1),
        Error::NoError
    );
    assert_eq!(
        test.decoder.get_bucket(bucket_id).map(Bucket::size),
        Some(bucket_length1 as usize)
    );
    // Check we can change it.
    assert_eq!(
        test.set_bucket_size(bucket_id, bucket_length2),
        Error::NoError
    );
    assert_eq!(
        test.decoder.get_bucket(bucket_id).map(Bucket::size),
        Some(bucket_length2 as usize)
    );
    // Check we can delete it.
    assert_eq!(test.set_bucket_size(bucket_id, 0), Error::NoError);
    assert_eq!(
        test.decoder.get_bucket(bucket_id).map(Bucket::size),
        Some(0)
    );
}

#[test]
fn set_bucket_data() {
    let mut test = CommonDecoderTest::new();
    let data = b"1234567890123456789\0";
    let bucket_id = 123;
    let invalid_bucket_id = 124;
    assert_eq!(
        test.set_bucket_size(bucket_id, data.len() as u32),
        Error::NoError
    );
    // Check the data is not there.
    assert_ne!(
        test.decoder
            .get_bucket(bucket_id)
            .map(|bucket| bucket.get_data_as_byte_span(0, data.len()).to_vec()),
        Some(data.to_vec())
    );
    // Check we can set it.
    let some_offset_in_shared_memory = 50;
    test.write_shm(some_offset_in_shared_memory, data);
    assert_eq!(
        test.set_bucket_data(
            bucket_id,
            0,
            data.len() as u32,
            test.valid_shm_id as u32,
            some_offset_in_shared_memory,
        ),
        Error::NoError
    );
    let bucket = test.decoder.get_bucket(bucket_id).expect("bucket");
    assert_eq!(bucket.get_data_as_byte_span(0, data.len()), data);

    // Check we can set it partially.
    let data2 = b"ABCEDFG\0";
    let some_offset_in_bucket = 5;
    test.write_shm(some_offset_in_shared_memory, data2);
    assert_eq!(
        test.set_bucket_data(
            bucket_id,
            some_offset_in_bucket,
            data2.len() as u32,
            test.valid_shm_id as u32,
            some_offset_in_shared_memory,
        ),
        Error::NoError
    );
    let bucket = test.decoder.get_bucket(bucket_id).expect("bucket");
    assert_eq!(
        bucket.get_data_as_byte_span(some_offset_in_bucket as usize, data2.len()),
        data2
    );
    let bucket_data = bucket.get_data_as_byte_span(0, data.len());
    // Check that nothing was affected outside of the updated area.
    let before = some_offset_in_bucket as usize - 1;
    let after = some_offset_in_bucket as usize + data2.len();
    assert_eq!(data[before], bucket_data[before]);
    assert_eq!(data[after], bucket_data[after]);

    // Check that it fails if the bucket_id is invalid.
    assert_ne!(
        test.set_bucket_data(
            invalid_bucket_id,
            some_offset_in_bucket,
            data2.len() as u32,
            test.valid_shm_id as u32,
            some_offset_in_shared_memory,
        ),
        Error::NoError
    );
    let bucket_size = test.decoder.get_bucket(bucket_id).map_or(0, Bucket::size) as u32;
    // Check that it fails if the offset is out of range.
    assert_ne!(
        test.set_bucket_data(
            bucket_id,
            bucket_size,
            1,
            test.valid_shm_id as u32,
            some_offset_in_shared_memory,
        ),
        Error::NoError
    );
    // Check that it fails if the size is out of range.
    assert_ne!(
        test.set_bucket_data(
            bucket_id,
            0,
            bucket_size + 1,
            test.valid_shm_id as u32,
            some_offset_in_shared_memory,
        ),
        Error::NoError
    );
}

#[test]
fn set_bucket_data_immediate() {
    let mut test = CommonDecoderTest::new();
    let data = b"1234567890123456789\0";
    let bucket_id = 123;
    let invalid_bucket_id = 124;
    assert_eq!(
        test.set_bucket_size(bucket_id, data.len() as u32),
        Error::NoError
    );
    // Check the data is not there.
    assert_ne!(
        test.decoder
            .get_bucket(bucket_id)
            .map(|bucket| bucket.get_data_as_byte_span(0, data.len()).to_vec()),
        Some(data.to_vec())
    );
    // Check we can set it.
    assert_eq!(
        test.set_bucket_data_immediate(bucket_id, 0, data.len() as u32, data),
        Error::NoError
    );
    let bucket = test.decoder.get_bucket(bucket_id).expect("bucket");
    assert_eq!(bucket.get_data_as_byte_span(0, data.len()), data);

    // Check we can set it partially.
    let data2 = b"ABCEDFG\0";
    let some_offset_in_bucket = 5;
    assert_eq!(
        test.set_bucket_data_immediate(bucket_id, some_offset_in_bucket, data2.len() as u32, data2),
        Error::NoError
    );
    let bucket = test.decoder.get_bucket(bucket_id).expect("bucket");
    assert_eq!(
        bucket.get_data_as_byte_span(some_offset_in_bucket as usize, data2.len()),
        data2
    );
    let bucket_data = bucket.get_data_as_byte_span(0, data.len());
    let before = some_offset_in_bucket as usize - 1;
    let after = some_offset_in_bucket as usize + data2.len();
    assert_eq!(data[before], bucket_data[before]);
    assert_eq!(data[after], bucket_data[after]);

    // Check that it fails if the bucket_id is invalid.
    assert_ne!(
        test.set_bucket_data_immediate(
            invalid_bucket_id,
            some_offset_in_bucket,
            data2.len() as u32,
            data2
        ),
        Error::NoError
    );
    // Check that it fails if the offset is out of range.
    let bucket_size = test.decoder.get_bucket(bucket_id).map_or(0, Bucket::size) as u32;
    assert_ne!(
        test.set_bucket_data_immediate(bucket_id, bucket_size, 1, &[0]),
        Error::NoError
    );
    // Check that it fails if the size is out of range of the bucket, as the C++
    // test does with `bucket->size() + 1`. The immediate data is long enough.
    assert_eq!(
        test.set_bucket_size(bucket_id, data2.len() as u32),
        Error::NoError
    );
    let bucket_size = test.decoder.get_bucket(bucket_id).map_or(0, Bucket::size) as u32;
    assert_ne!(
        test.set_bucket_data_immediate(bucket_id, 0, bucket_size + 1, data),
        Error::NoError
    );
}

#[test]
fn get_bucket_start() {
    let mut test = CommonDecoderTest::new();
    let data = b"1234567890123456789\0";
    let zero = [0u8; 20];
    let bucket_size = data.len() as u32;
    let bucket_id = 123;
    let invalid_bucket_id = 124;
    let valid = test.valid_shm_id as u32;

    // Put data in the bucket.
    assert_eq!(test.set_bucket_size(bucket_id, bucket_size), Error::NoError);
    let some_offset_in_shared_memory = 50;
    test.write_shm(some_offset_in_shared_memory, data);
    assert_eq!(
        test.set_bucket_data(
            bucket_id,
            0,
            bucket_size,
            valid,
            some_offset_in_shared_memory
        ),
        Error::NoError
    );

    // Check that the size is correct with no data buffer.
    test.write_shm(some_offset_in_shared_memory, &0u32.to_le_bytes());
    assert_eq!(
        test.execute(
            CommandId::GetBucketStart,
            &[0, bucket_id, valid, some_offset_in_shared_memory, 0, 0, 0],
        ),
        Error::NoError
    );
    assert_eq!(
        test.read_shm(some_offset_in_shared_memory, 4),
        bucket_size.to_le_bytes()
    );

    // Check that the data is copied with a data buffer.
    let data_offset_in_shared_memory = 54;
    test.write_shm(some_offset_in_shared_memory, &0u32.to_le_bytes());
    test.write_shm(data_offset_in_shared_memory, &[0u8; 20]);
    assert_eq!(
        test.execute(
            CommandId::GetBucketStart,
            &[
                0,
                bucket_id,
                valid,
                some_offset_in_shared_memory,
                bucket_size,
                valid,
                data_offset_in_shared_memory,
            ],
        ),
        Error::NoError
    );
    assert_eq!(
        test.read_shm(some_offset_in_shared_memory, 4),
        bucket_size.to_le_bytes()
    );
    assert_eq!(
        test.read_shm(data_offset_in_shared_memory, bucket_size),
        data
    );

    // Check that we can get a piece.
    test.write_shm(some_offset_in_shared_memory, &0u32.to_le_bytes());
    test.write_shm(data_offset_in_shared_memory, &[0u8; 20]);
    let piece_size = bucket_size / 2;
    assert_eq!(
        test.execute(
            CommandId::GetBucketStart,
            &[
                0,
                bucket_id,
                valid,
                some_offset_in_shared_memory,
                piece_size,
                valid,
                data_offset_in_shared_memory,
            ],
        ),
        Error::NoError
    );
    assert_eq!(
        test.read_shm(some_offset_in_shared_memory, 4),
        bucket_size.to_le_bytes()
    );
    let piece = piece_size as usize;
    assert_eq!(
        test.read_shm(data_offset_in_shared_memory, piece_size),
        &data[..piece]
    );
    assert_eq!(
        test.read_shm(
            data_offset_in_shared_memory + piece_size,
            bucket_size - piece_size
        ),
        &zero[..(bucket_size - piece_size) as usize]
    );

    // Check that it fails if the result_id is invalid.
    assert_ne!(
        test.execute(
            CommandId::GetBucketStart,
            &[
                0,
                invalid_bucket_id,
                valid,
                some_offset_in_shared_memory,
                0,
                0,
                0
            ],
        ),
        Error::NoError
    );
    // Check that it fails if the data_id is invalid.
    assert_ne!(
        test.execute(
            CommandId::GetBucketStart,
            &[
                0,
                bucket_id,
                valid,
                some_offset_in_shared_memory,
                1,
                INVALID_SHM_ID,
                0,
            ],
        ),
        Error::NoError
    );
    // Check that it fails if the data_size is invalid.
    assert_ne!(
        test.execute(
            CommandId::GetBucketStart,
            &[0, bucket_id, valid, some_offset_in_shared_memory, 1, 0, 0],
        ),
        Error::NoError
    );
    assert_ne!(
        test.execute(
            CommandId::GetBucketStart,
            &[
                0,
                bucket_id,
                valid,
                some_offset_in_shared_memory,
                BUFFER_SIZE + 1,
                valid,
                0,
            ],
        ),
        Error::NoError
    );
    // Check that it fails if the data_offset is invalid.
    assert_ne!(
        test.execute(
            CommandId::GetBucketStart,
            &[0, bucket_id, valid, some_offset_in_shared_memory, 0, 0, 1],
        ),
        Error::NoError
    );
    assert_ne!(
        test.execute(
            CommandId::GetBucketStart,
            &[
                0,
                bucket_id,
                valid,
                some_offset_in_shared_memory,
                BUFFER_SIZE,
                valid,
                1,
            ],
        ),
        Error::NoError
    );
    // Check that it fails if the result is not set to zero.
    test.write_shm(some_offset_in_shared_memory, &1u32.to_le_bytes());
    assert_ne!(
        test.execute(
            CommandId::GetBucketStart,
            &[0, bucket_id, valid, some_offset_in_shared_memory, 0, 0, 0],
        ),
        Error::NoError
    );
}

#[test]
fn get_bucket_data() {
    let mut test = CommonDecoderTest::new();
    let data = b"1234567890123456789\0";
    let zero = [0u8; 20];
    let bucket_id = 123;
    let invalid_bucket_id = 124;
    let valid = test.valid_shm_id as u32;
    assert_eq!(
        test.set_bucket_size(bucket_id, data.len() as u32),
        Error::NoError
    );
    let some_offset_in_shared_memory = 50;
    test.write_shm(some_offset_in_shared_memory, data);
    assert_eq!(
        test.set_bucket_data(
            bucket_id,
            0,
            data.len() as u32,
            valid,
            some_offset_in_shared_memory,
        ),
        Error::NoError
    );

    // Check we can get the whole thing.
    test.write_shm(some_offset_in_shared_memory, &zero);
    assert_eq!(
        test.execute(
            CommandId::GetBucketData,
            &[
                0,
                bucket_id,
                0,
                data.len() as u32,
                valid,
                some_offset_in_shared_memory
            ],
        ),
        Error::NoError
    );
    assert_eq!(
        test.read_shm(some_offset_in_shared_memory, data.len() as u32),
        data
    );

    // Check we can get a piece. The byte before the piece must not change.
    let some_offset_in_bucket = 5u32;
    let length_of_piece = 6u32;
    let sentinel = 0xffu8;
    test.write_shm(some_offset_in_shared_memory, &zero);
    test.write_shm(some_offset_in_shared_memory - 1, &[sentinel]);
    assert_eq!(
        test.execute(
            CommandId::GetBucketData,
            &[
                0,
                bucket_id,
                some_offset_in_bucket,
                length_of_piece,
                valid,
                some_offset_in_shared_memory,
            ],
        ),
        Error::NoError
    );
    let piece = some_offset_in_bucket as usize..(some_offset_in_bucket + length_of_piece) as usize;
    assert_eq!(
        test.read_shm(some_offset_in_shared_memory, length_of_piece),
        &data[piece]
    );
    assert_eq!(
        test.read_shm(
            some_offset_in_shared_memory + length_of_piece,
            data.len() as u32 - length_of_piece
        ),
        &zero[..data.len() - length_of_piece as usize]
    );
    assert_eq!(
        test.read_shm(some_offset_in_shared_memory - 1, 1),
        [sentinel]
    );

    // Check that it fails if the bucket_id is invalid.
    assert_ne!(
        test.execute(
            CommandId::GetBucketData,
            &[
                0,
                invalid_bucket_id,
                some_offset_in_bucket,
                data.len() as u32,
                valid,
                some_offset_in_shared_memory,
            ],
        ),
        Error::NoError
    );
    // Check that it fails if the offset is invalid.
    assert_ne!(
        test.execute(
            CommandId::GetBucketData,
            &[
                0,
                bucket_id,
                data.len() as u32 + 1,
                1,
                valid,
                some_offset_in_shared_memory,
            ],
        ),
        Error::NoError
    );
    // Check that it fails if the size is invalid.
    assert_ne!(
        test.execute(
            CommandId::GetBucketData,
            &[
                0,
                bucket_id,
                0,
                data.len() as u32 + 1,
                valid,
                some_offset_in_shared_memory,
            ],
        ),
        Error::NoError
    );
}

#[test]
fn insert_fence_sync_releases_the_fence() {
    let mut test = CommonDecoderTest::new();
    // The release count is split in two words, low word first.
    assert_eq!(
        test.execute(CommandId::InsertFenceSync, &[0, 7, 1]),
        Error::NoError
    );
    assert_eq!(test.client.fence_release_count.get(), 1);
    assert_eq!(test.client.last_fence_release.get(), (1 << 32) + 7);
}

#[test]
fn get_as_strings_success() {
    let mut bucket = Bucket::new();
    let bucket_size = 19;
    bucket.set_size(bucket_size);
    let mut write_offset = 0;
    let count: i32 = 2;
    assert!(bucket.set_data(&count.to_ne_bytes(), write_offset));
    write_offset += 4;
    let sizes: [i32; 2] = [2, 3];
    for size in sizes {
        assert!(bucket.set_data(&size.to_ne_bytes(), write_offset));
        write_offset += 4;
    }
    let str0 = [b'a', b'b', 0];
    assert!(bucket.set_data(&str0, write_offset));
    write_offset += str0.len();
    let str1 = [b'x', b'y', b'z', 0];
    assert!(bucket.set_data(&str1, write_offset));
    write_offset += str1.len();
    assert_eq!(write_offset, bucket_size);

    let strings = bucket.get_as_strings().expect("valid strings");
    assert_eq!(strings.len(), count as usize);
    assert_eq!(strings[0], b"ab");
    assert_eq!(strings[1], b"xyz");
}

// Regression test for https://issues.chromium.org/487755344 where negative
// GLint sizes were not validated.
#[test]
fn get_as_strings_strings_size_negative() {
    let mut bucket = Bucket::new();
    bucket.set_size(14);
    assert!(bucket.set_data(&2i32.to_ne_bytes(), 0));
    assert!(bucket.set_data(&1i32.to_ne_bytes(), 4));
    assert!(bucket.set_data(&(-1i32).to_ne_bytes(), 8));
    assert!(bucket.set_data(&[b'A', 0], 12));
    assert!(bucket.get_as_strings().is_none());
}

// Test that GetAsStrings rejects strings that are not NUL-terminated.
#[test]
fn get_as_strings_missing_nul_terminator() {
    let mut bucket = Bucket::new();
    // Layout: count=1, length0=2, followed by 3 bytes of string data where the
    // byte at the expected NUL position is not zero.
    let bucket_size = 4 + 4 + 3;
    bucket.set_size(bucket_size);
    assert!(bucket.set_data(&1i32.to_ne_bytes(), 0));
    assert!(bucket.set_data(&2i32.to_ne_bytes(), 4));
    // "abc" instead of "ab\0", so the NUL terminator is missing.
    assert!(bucket.set_data(b"abc", 8));
    assert!(bucket.get_as_strings().is_none());
}
