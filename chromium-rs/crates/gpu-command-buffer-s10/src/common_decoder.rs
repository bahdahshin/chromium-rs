// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/common_decoder.h` and `.cc`.
//!
//! The commands are read from a byte slice that starts at the command. Each
//! 32-bit word of the command is read little-endian, which is the layout that
//! the C++ uses on the platforms that are ported. The C++ pointers into shared
//! memory are [`SharedMemoryRange`]s: a buffer and a range of it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::mem::size_of;
use std::rc::Rc;

use chrome_services_s2::gpu::command_buffer::service::decoder_client::DecoderClient;
use gpu_command_buffer_s1::buffer::Buffer;
use gpu_command_buffer_s1::cmd_buffer_common::{
    cmd, Command, GetBucketData, GetBucketStart, InsertFenceSync, Noop, SetBucketData,
    SetBucketDataImmediate, SetBucketSize, SetToken, COMMAND_BUFFER_ENTRY_SIZE,
};
use gpu_command_buffer_s1::constants::error::Error;
use gpu_command_buffer_s9::gpu::command_buffer::service::command_buffer_service::CommandBufferServiceBase;

/// `CommonDecoder::kMaxStackDepth`.
pub const MAX_STACK_DEPTH: u32 = 32;

/// `kDefaultMaxBucketSize`: 1 GB.
const DEFAULT_MAX_BUCKET_SIZE: usize = 1 << 30;

/// A type whose bytes can be read as an array of values: `T` is trivially
/// copyable in the C++. The values are read in native byte order.
pub trait TriviallyCopyable: Copy {
    /// `sizeof(T)`.
    const SIZE: usize;
    /// `alignof(T)`.
    const ALIGN: usize;

    /// Reads one value from exactly `SIZE` bytes. Returns `None` if the length
    /// is not `SIZE`.
    fn from_ne_bytes_slice(bytes: &[u8]) -> Option<Self>;
}

macro_rules! impl_trivially_copyable {
    ($($t:ty),* $(,)?) => {
        $(
            impl TriviallyCopyable for $t {
                const SIZE: usize = size_of::<$t>();
                const ALIGN: usize = std::mem::align_of::<$t>();

                fn from_ne_bytes_slice(bytes: &[u8]) -> Option<Self> {
                    Some(<$t>::from_ne_bytes(bytes.try_into().ok()?))
                }
            }
        )*
    };
}

impl_trivially_copyable!(u8, i8, u16, i16, u32, i32, u64, i64, f32, f64);

/// The hooks that a subclass of `CommonDecoder` overrides in C++.
pub trait CommandProcessingHooks {
    /// `ExitCommandProcessingEarly()`: exits the command processing loop, so
    /// that the caller can check the scheduling state. Does nothing by default.
    fn exit_command_processing_early(&mut self) {}
}

/// The hooks of a `CommonDecoder` that is not subclassed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoHooks;

impl CommandProcessingHooks for NoHooks {}

/// `CommonDecoder::Bucket`: a buffer that collects data across a command
/// buffer.
///
/// The size of a bucket is the length of its data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bucket {
    data: Vec<u8>,
}

impl Bucket {
    /// `Bucket()`: an empty bucket.
    pub fn new() -> Self {
        Self::default()
    }

    /// `size()`.
    pub fn size(&self) -> usize {
        self.data.len()
    }

    /// `GetDataAsSpan<T>(offset, count)`. Returns a copy of `count` values of
    /// type `T` that start at byte `offset`. Returns an empty vector if the
    /// range is out of bounds. The C++ returns a view, and this is a copy.
    pub fn get_data_as_span<T: TriviallyCopyable>(&self, offset: usize, count: usize) -> Vec<T> {
        let Some(byte_count) = count.checked_mul(T::SIZE) else {
            return Vec::new();
        };
        let bytes = self.get_data_as_byte_span(offset, byte_count);
        bytes
            .chunks_exact(T::SIZE)
            .filter_map(T::from_ne_bytes_slice)
            .collect()
    }

    /// `GetDataAsByteSpan(offset, size)`. Returns an empty span if the range is
    /// out of bounds, so an empty span can also be a valid zero-sized request.
    pub fn get_data_as_byte_span(&self, offset: usize, size: usize) -> &[u8] {
        if self.offset_size_valid(offset, size) {
            self.data.get(offset..offset + size).unwrap_or_default()
        } else {
            &[]
        }
    }

    /// `GetDataAsByteSpan(offset, size)` for writing.
    pub fn get_data_as_byte_span_mut(&mut self, offset: usize, size: usize) -> &mut [u8] {
        if self.offset_size_valid(offset, size) {
            self.data.get_mut(offset..offset + size).unwrap_or_default()
        } else {
            &mut []
        }
    }

    /// `SetSize(size)`. Changing the size zeroes the data. The same size keeps
    /// the data.
    pub fn set_size(&mut self, size: usize) {
        if size != self.size() {
            // WithSize() value-initializes the elements, so the data is zeroed.
            self.data = vec![0; size];
        }
    }

    /// `SetData(src, offset)`. Returns false, and changes nothing, if `offset`
    /// or `src.len()` is out of range.
    pub fn set_data(&mut self, src: &[u8], offset: usize) -> bool {
        if !self.offset_size_valid(offset, src.len()) {
            return false;
        }
        let end = offset + src.len();
        match self.data.get_mut(offset..end) {
            Some(destination) => {
                destination.copy_from_slice(src);
                true
            }
            None => false,
        }
    }

    /// `SetFromString(str)`. `None` is the null pointer of the C++: it clears
    /// the bucket. Otherwise the string is stored up to its first NUL byte,
    /// followed by a NUL byte, as the C++ reads a C string.
    pub fn set_from_string(&mut self, str: Option<&[u8]>) {
        // Strings are passed NUL terminated to distinguish an empty string from
        // no string.
        let Some(bytes) = str else {
            self.set_size(0);
            return;
        };
        let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        let text = bytes.get(..len).unwrap_or_default();
        self.set_size(len + 1);
        self.set_data(text, 0);
        if let Some(last) = self.data.last_mut() {
            *last = 0;
        }
    }

    /// `GetAsString(str)`. Returns the bytes without the final NUL byte. Returns
    /// `None` if the bucket is empty, which means there is no string. The bytes
    /// are not checked to be UTF-8.
    pub fn get_as_string(&self) -> Option<Vec<u8>> {
        if self.size() == 0 {
            return None;
        }
        Some(self.get_data_as_byte_span(0, self.size() - 1).to_vec())
    }

    /// `GetAsStrings()`. Returns views of the strings in the bucket: a native
    /// `int32` count, then the length of each string, then the strings, each
    /// followed by a NUL byte. Returns `None` if the bucket does not hold a
    /// valid string array.
    pub fn get_as_strings(&self) -> Option<Vec<&[u8]>> {
        let bucket_size = self.size();
        if bucket_size < size_of::<i32>() {
            return None;
        }
        let mut reader = SpanReader::new(self.get_data_as_byte_span(0, bucket_size));

        let count = reader.read_i32()?;
        if count < 0 {
            return None;
        }

        // The untrusted count does not decide the allocation: each length takes
        // 4 bytes, so the reader fails once the bucket runs out of data.
        let mut lengths = Vec::new();
        for _ in 0..count {
            let length = reader.read_i32()?;
            let length = usize::try_from(length).ok()?;
            lengths.push(length);
        }

        let mut strings = Vec::with_capacity(lengths.len());
        for length in lengths {
            let bytes = reader.read(length.checked_add(1)?)?;
            let (terminator, text) = bytes.split_last()?;
            if *terminator != 0 {
                return None;
            }
            strings.push(text);
        }

        if reader.remaining() != 0 {
            return None;
        }
        Some(strings)
    }

    /// `OffsetSizeValid(offset, size)`: the range is inside the bucket, and
    /// `offset + size` does not overflow.
    fn offset_size_valid(&self, offset: usize, size: usize) -> bool {
        offset
            .checked_add(size)
            .is_some_and(|end| end <= self.size())
    }
}

/// `base::SpanReader` for the native-endian reads of `GetAsStrings`.
struct SpanReader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> SpanReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    /// `Read(size)`: the next `size` bytes, or `None` if there are not enough.
    fn read(&mut self, size: usize) -> Option<&'a [u8]> {
        let end = self.position.checked_add(size)?;
        let bytes = self.data.get(self.position..end)?;
        self.position = end;
        Some(bytes)
    }

    /// `ReadI32NativeEndian()`.
    fn read_i32(&mut self) -> Option<i32> {
        i32::from_ne_bytes_slice(self.read(size_of::<i32>())?)
    }

    /// `remaining()`.
    fn remaining(&self) -> usize {
        self.data.len() - self.position
    }
}

/// A range of a shared memory buffer, the C++ pointer into shared memory.
#[derive(Clone, Debug)]
pub struct SharedMemoryRange {
    buffer: Rc<Buffer>,
    offset: u32,
    size: u32,
}

impl SharedMemoryRange {
    /// The offset of the range in its buffer.
    pub fn offset(&self) -> u32 {
        self.offset
    }

    /// The size of the range, in bytes.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// Reads the bytes of the range. Returns `None` if the range is not in its
    /// buffer.
    pub fn read(&self) -> Option<Vec<u8>> {
        self.buffer.read_bytes(self.offset, self.size)
    }

    /// `copy_from`: writes `data`, which must be as long as the range. Returns
    /// false, and writes nothing, if the lengths differ.
    pub fn copy_from(&self, data: &[u8]) -> bool {
        data.len() == self.size as usize && self.buffer.write_bytes(self.offset, data)
    }

    /// `copy_prefix_from`: writes `data` at the start of the range. Returns
    /// false, and writes nothing, if `data` is longer than the range.
    pub fn copy_prefix_from(&self, data: &[u8]) -> bool {
        data.len() <= self.size as usize && self.buffer.write_bytes(self.offset, data)
    }
}

/// `CommonDecoder::CommandInfo`: how to handle one common command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CommandInfo {
    id: cmd::CommandId,
    arg_flags: cmd::ArgFlags,
    cmd_flags: u8,
    arg_count: u16,
}

impl CommandInfo {
    /// The info of a command type `T`. `arg_count` is the number of entries
    /// after the header, as in `sizeof(cmd::name) / sizeof(CommandBufferEntry) - 1`.
    const fn of<T: Command>() -> Self {
        Self {
            id: T::CMD_ID,
            arg_flags: T::ARG_FLAGS,
            cmd_flags: T::CMD_FLAGS,
            arg_count: (size_of::<T>() / COMMAND_BUFFER_ENTRY_SIZE - 1) as u16,
        }
    }
}

/// `CommonDecoder::command_info`, indexed by the command number.
const COMMAND_INFO: [CommandInfo; cmd::NUM_COMMANDS as usize] = [
    CommandInfo::of::<Noop>(),
    CommandInfo::of::<SetToken>(),
    CommandInfo::of::<SetBucketSize>(),
    CommandInfo::of::<SetBucketData>(),
    CommandInfo::of::<SetBucketDataImmediate>(),
    CommandInfo::of::<GetBucketStart>(),
    CommandInfo::of::<GetBucketData>(),
    CommandInfo::of::<InsertFenceSync>(),
];

/// Reads the 32-bit word at `index` of a command: word 0 is the header. Returns
/// `None` if the command is too short.
fn word(data: &[u8], index: usize) -> Option<u32> {
    let start = index.checked_mul(COMMAND_BUFFER_ENTRY_SIZE)?;
    let end = start.checked_add(COMMAND_BUFFER_ENTRY_SIZE)?;
    let bytes: [u8; 4] = data.get(start..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

/// `gpu::CommonDecoder`: the commands that every command buffer decoder
/// handles, and the buckets.
pub struct CommonDecoder<H: CommandProcessingHooks = NoHooks> {
    command_buffer_service: Rc<RefCell<dyn CommandBufferServiceBase>>,
    client: Rc<dyn DecoderClient>,
    max_bucket_size: usize,
    buckets: BTreeMap<u32, Box<Bucket>>,
    hooks: H,
}

impl CommonDecoder<NoHooks> {
    /// `CommonDecoder(client, command_buffer_service)`.
    pub fn new(
        client: Rc<dyn DecoderClient>,
        command_buffer_service: Rc<RefCell<dyn CommandBufferServiceBase>>,
    ) -> Self {
        Self::with_hooks(client, command_buffer_service, NoHooks)
    }
}

impl<H: CommandProcessingHooks> CommonDecoder<H> {
    /// `CommonDecoder(client, command_buffer_service)` for a subclass, whose
    /// hooks are `hooks`.
    pub fn with_hooks(
        client: Rc<dyn DecoderClient>,
        command_buffer_service: Rc<RefCell<dyn CommandBufferServiceBase>>,
        hooks: H,
    ) -> Self {
        Self {
            command_buffer_service,
            client,
            max_bucket_size: DEFAULT_MAX_BUCKET_SIZE,
            buckets: BTreeMap::new(),
            hooks,
        }
    }

    /// `command_buffer_service()`.
    pub fn command_buffer_service(&self) -> Rc<RefCell<dyn CommandBufferServiceBase>> {
        Rc::clone(&self.command_buffer_service)
    }

    /// `client()`.
    pub fn client(&self) -> Rc<dyn DecoderClient> {
        Rc::clone(&self.client)
    }

    /// The hooks of the subclass.
    pub fn hooks(&self) -> &H {
        &self.hooks
    }

    /// `set_max_bucket_size(max_bucket_size)`.
    pub fn set_max_bucket_size(&mut self, max_bucket_size: usize) {
        self.max_bucket_size = max_bucket_size;
    }

    /// `CreateBucket(bucket_id)`: creates the bucket, or returns the one that
    /// exists.
    pub fn create_bucket(&mut self, bucket_id: u32) -> &mut Bucket {
        self.buckets
            .entry(bucket_id)
            .or_insert_with(|| Box::new(Bucket::new()))
    }

    /// `GetBucket(bucket_id)`. Returns `None` if the bucket does not exist.
    pub fn get_bucket(&self, bucket_id: u32) -> Option<&Bucket> {
        self.buckets.get(&bucket_id).map(|bucket| bucket.as_ref())
    }

    /// `GetAddressAndCheckSize(shm_id, offset, size)`. Returns `None` if
    /// `shm_id` is not a valid buffer, or if the range is not in the buffer.
    pub fn get_address_and_check_size(
        &self,
        shm_id: u32,
        offset: u32,
        size: u32,
    ) -> Option<SharedMemoryRange> {
        let buffer = self.get_transfer_buffer(shm_id)?;
        buffer.get_data_address(offset, size)?;
        Some(SharedMemoryRange {
            buffer,
            offset,
            size,
        })
    }

    /// `GetAddressAndSize(shm_id, offset, minimum_size, &size)`. Returns the
    /// range from `offset` to the end of the buffer, whose `size()` is the
    /// remaining size. Returns `None` if the buffer is not valid or has less
    /// than `minimum_size` bytes after `offset`.
    pub fn get_address_and_size(
        &self,
        shm_id: u32,
        offset: u32,
        minimum_size: u32,
    ) -> Option<SharedMemoryRange> {
        let buffer = self.get_transfer_buffer(shm_id)?;
        if buffer.get_remaining_size(offset) < minimum_size {
            return None;
        }
        let mut size = 0;
        buffer.get_data_address_and_size(offset, &mut size)?;
        Some(SharedMemoryRange {
            buffer,
            offset,
            size,
        })
    }

    /// `GetSharedMemorySize(shm_id, offset)`: the bytes after `offset`, or 0 if
    /// the buffer is not valid.
    pub fn get_shared_memory_size(&self, shm_id: u32, offset: u32) -> u32 {
        self.get_transfer_buffer(shm_id)
            .map_or(0, |buffer| buffer.get_remaining_size(offset))
    }

    /// `GetSharedMemoryBuffer(shm_id)`: the buffer itself.
    pub fn get_shared_memory_buffer(&self, shm_id: u32) -> Option<Rc<Buffer>> {
        self.get_transfer_buffer(shm_id)
    }

    /// `GetSharedMemoryAsSpan<T>(shm_id, offset, element_count)`. Returns a copy
    /// of the values, or `None` if the range is not in the buffer, if the byte
    /// count overflows, or if `offset` is not aligned for `T`. The C++ returns a
    /// view, and this is a copy.
    pub fn get_shared_memory_as_span<T: TriviallyCopyable>(
        &self,
        shm_id: u32,
        offset: u32,
        element_count: usize,
    ) -> Option<Vec<T>> {
        // Prevent integer overflow exploits on large element counts.
        let size_in_bytes = u32::try_from(element_count.checked_mul(T::SIZE)?).ok()?;
        let range = self.get_shared_memory_as_byte_span(shm_id, offset, size_in_bytes)?;
        let bytes = range.read()?;

        // Protect against partial reads or out-of-bounds shared memory access.
        if bytes.len() != size_in_bytes as usize {
            return None;
        }

        // Zero-count draw calls are valid without the alignment check.
        if element_count == 0 {
            return Some(Vec::new());
        }

        // The shared memory is aligned at its start, so the offset decides it.
        if !(offset as usize).is_multiple_of(T::ALIGN) {
            return None;
        }

        Some(
            bytes
                .chunks_exact(T::SIZE)
                .filter_map(T::from_ne_bytes_slice)
                .collect(),
        )
    }

    /// `GetSharedMemoryAsByteSpan(shm_id, offset, size_in_bytes)`. Returns
    /// `None` if the buffer is not valid, or if the range is not in the buffer.
    fn get_shared_memory_as_byte_span(
        &self,
        shm_id: u32,
        offset: u32,
        size_in_bytes: u32,
    ) -> Option<SharedMemoryRange> {
        let buffer = self.get_transfer_buffer(shm_id)?;
        let end = offset.checked_add(size_in_bytes)?;
        if end > buffer.size() {
            return None;
        }
        Some(SharedMemoryRange {
            buffer,
            offset,
            size: size_in_bytes,
        })
    }

    /// `GetTransferBuffer(shm_id)` of the command buffer service. The C++
    /// converts the id to `int32_t`.
    fn get_transfer_buffer(&self, shm_id: u32) -> Option<Rc<Buffer>> {
        self.command_buffer_service
            .borrow_mut()
            .get_transfer_buffer(shm_id as i32)
    }

    /// `DoCommonCommand(command, arg_count, cmd_data)`. `cmd_data` starts at the
    /// command, and holds its `arg_count + 1` words and the immediate data.
    /// Returns the error of the command.
    pub fn do_common_command(&mut self, command: u32, arg_count: u32, cmd_data: &[u8]) -> Error {
        let Some(info) = usize::try_from(command)
            .ok()
            .and_then(|index| COMMAND_INFO.get(index))
        else {
            return Error::UnknownCommand;
        };
        let info_arg_count = u32::from(info.arg_count);
        let immediate_data_size = match info.arg_flags {
            cmd::ArgFlags::Fixed if arg_count == info_arg_count => 0,
            cmd::ArgFlags::AtLeastN if arg_count >= info_arg_count => {
                arg_count.wrapping_sub(info_arg_count).wrapping_mul(4)
            }
            _ => return Error::InvalidArguments,
        };
        let id = info.id;
        match id {
            cmd::CommandId::Noop => self.handle_noop(immediate_data_size, cmd_data),
            cmd::CommandId::SetToken => self.handle_set_token(immediate_data_size, cmd_data),
            cmd::CommandId::SetBucketSize => {
                self.handle_set_bucket_size(immediate_data_size, cmd_data)
            }
            cmd::CommandId::SetBucketData => {
                self.handle_set_bucket_data(immediate_data_size, cmd_data)
            }
            cmd::CommandId::SetBucketDataImmediate => {
                self.handle_set_bucket_data_immediate(immediate_data_size, cmd_data)
            }
            cmd::CommandId::GetBucketStart => {
                self.handle_get_bucket_start(immediate_data_size, cmd_data)
            }
            cmd::CommandId::GetBucketData => {
                self.handle_get_bucket_data(immediate_data_size, cmd_data)
            }
            cmd::CommandId::InsertFenceSync => {
                self.handle_insert_fence_sync(immediate_data_size, cmd_data)
            }
        }
    }

    /// `GetCommonCommandName(command_id)`.
    pub fn get_common_command_name(&self, command_id: cmd::CommandId) -> &'static str {
        cmd::get_command_name(command_id as u32)
    }

    /// `HandleNoop`.
    fn handle_noop(&mut self, _immediate_data_size: u32, _cmd_data: &[u8]) -> Error {
        Error::NoError
    }

    /// `HandleSetToken`.
    fn handle_set_token(&mut self, _immediate_data_size: u32, cmd_data: &[u8]) -> Error {
        let Some(token) = word(cmd_data, 1) else {
            return Error::InvalidArguments;
        };
        self.command_buffer_service
            .borrow_mut()
            .set_token(token as i32);
        Error::NoError
    }

    /// `HandleSetBucketSize`.
    fn handle_set_bucket_size(&mut self, _immediate_data_size: u32, cmd_data: &[u8]) -> Error {
        let (Some(bucket_id), Some(size)) = (word(cmd_data, 1), word(cmd_data, 2)) else {
            return Error::InvalidArguments;
        };
        if size as usize > self.max_bucket_size {
            return Error::OutOfBounds;
        }
        self.create_bucket(bucket_id).set_size(size as usize);
        Error::NoError
    }

    /// `HandleSetBucketData`.
    fn handle_set_bucket_data(&mut self, _immediate_data_size: u32, cmd_data: &[u8]) -> Error {
        let (Some(bucket_id), Some(offset), Some(size), Some(shm_id), Some(shm_offset)) = (
            word(cmd_data, 1),
            word(cmd_data, 2),
            word(cmd_data, 3),
            word(cmd_data, 4),
            word(cmd_data, 5),
        ) else {
            return Error::InvalidArguments;
        };
        let Some(data) = self
            .get_shared_memory_as_byte_span(shm_id, shm_offset, size)
            .and_then(|range| range.read())
        else {
            return Error::InvalidArguments;
        };
        let Some(bucket) = self.buckets.get_mut(&bucket_id) else {
            return Error::InvalidArguments;
        };
        if !bucket.set_data(&data, offset as usize) {
            return Error::InvalidArguments;
        }
        Error::NoError
    }

    /// `HandleSetBucketDataImmediate`. The data follows the struct in the
    /// command.
    fn handle_set_bucket_data_immediate(
        &mut self,
        immediate_data_size: u32,
        cmd_data: &[u8],
    ) -> Error {
        let (Some(bucket_id), Some(offset), Some(size)) =
            (word(cmd_data, 1), word(cmd_data, 2), word(cmd_data, 3))
        else {
            return Error::InvalidArguments;
        };
        if size > immediate_data_size {
            return Error::InvalidArguments;
        }
        let struct_size = size_of::<SetBucketDataImmediate>();
        let Some(data) = usize::try_from(size)
            .ok()
            .and_then(|size| cmd_data.get(struct_size..struct_size.checked_add(size)?))
        else {
            return Error::InvalidArguments;
        };
        let Some(bucket) = self.buckets.get_mut(&bucket_id) else {
            return Error::InvalidArguments;
        };
        if !bucket.set_data(data, offset as usize) {
            return Error::InvalidArguments;
        }
        Error::NoError
    }

    /// `HandleGetBucketStart`. Writes the size of the bucket into the result,
    /// and copies the start of the bucket to the data buffer.
    fn handle_get_bucket_start(&mut self, _immediate_data_size: u32, cmd_data: &[u8]) -> Error {
        let (
            Some(bucket_id),
            Some(result_memory_id),
            Some(result_memory_offset),
            Some(data_memory_size),
            Some(data_memory_id),
            Some(data_memory_offset),
        ) = (
            word(cmd_data, 1),
            word(cmd_data, 2),
            word(cmd_data, 3),
            word(cmd_data, 4),
            word(cmd_data, 5),
            word(cmd_data, 6),
        )
        else {
            return Error::InvalidArguments;
        };
        let result = self.get_address_and_check_size(
            result_memory_id,
            result_memory_offset,
            size_of::<u32>() as u32,
        );
        let data = if data_memory_size != 0 || data_memory_id != 0 || data_memory_offset != 0 {
            match self.get_shared_memory_as_byte_span(
                data_memory_id,
                data_memory_offset,
                data_memory_size,
            ) {
                Some(range) => Some(range),
                None => return Error::InvalidArguments,
            }
        } else {
            None
        };
        let Some(result) = result else {
            return Error::InvalidArguments;
        };
        // Check that the client initialized the result.
        match result.read().as_deref().map(u32_from_ne_bytes) {
            Some(Some(0)) => {}
            _ => return Error::InvalidArguments,
        }
        let Some(bucket) = self.get_bucket(bucket_id) else {
            return Error::InvalidArguments;
        };
        let bucket_size = bucket.size() as u32;
        if !result.copy_from(&bucket_size.to_ne_bytes()) {
            return Error::InvalidArguments;
        }
        if let Some(data) = data {
            let size = data_memory_size.min(bucket_size) as usize;
            let prefix = bucket.get_data_as_byte_span(0, size).to_vec();
            if !data.copy_prefix_from(&prefix) {
                return Error::InvalidArguments;
            }
        }
        Error::NoError
    }

    /// `HandleGetBucketData`.
    fn handle_get_bucket_data(&mut self, _immediate_data_size: u32, cmd_data: &[u8]) -> Error {
        let (Some(bucket_id), Some(offset), Some(size), Some(shm_id), Some(shm_offset)) = (
            word(cmd_data, 1),
            word(cmd_data, 2),
            word(cmd_data, 3),
            word(cmd_data, 4),
            word(cmd_data, 5),
        ) else {
            return Error::InvalidArguments;
        };
        let Some(data) = self.get_shared_memory_as_byte_span(shm_id, shm_offset, size) else {
            return Error::InvalidArguments;
        };
        let Some(bucket) = self.get_bucket(bucket_id) else {
            return Error::InvalidArguments;
        };
        // An empty span is returned both for a valid zero-sized request and for
        // an out-of-range one, so the range is checked here.
        let Some(end) = (offset as usize).checked_add(size as usize) else {
            return Error::InvalidArguments;
        };
        if end > bucket.size() {
            return Error::InvalidArguments;
        }
        let bytes = bucket
            .get_data_as_byte_span(offset as usize, size as usize)
            .to_vec();
        if !data.copy_from(&bytes) {
            return Error::InvalidArguments;
        }
        Error::NoError
    }

    /// `HandleInsertFenceSync`.
    fn handle_insert_fence_sync(&mut self, _immediate_data_size: u32, cmd_data: &[u8]) -> Error {
        let (Some(low), Some(high)) = (word(cmd_data, 1), word(cmd_data, 2)) else {
            return Error::InvalidArguments;
        };
        let release_count = (u64::from(high) << 32) + u64::from(low);
        self.client.on_fence_sync_release(release_count);
        // Exit the inner command processing loop, so that the scheduling state
        // is checked and the loop yields if a higher priority context is ready.
        self.hooks.exit_command_processing_early();
        Error::NoError
    }
}

/// Reads a native-endian `u32` from exactly four bytes.
fn u32_from_ne_bytes(bytes: &[u8]) -> Option<u32> {
    let array: [u8; 4] = bytes.try_into().ok()?;
    Some(u32::from_ne_bytes(array))
}

#[cfg(test)]
mod tests;
