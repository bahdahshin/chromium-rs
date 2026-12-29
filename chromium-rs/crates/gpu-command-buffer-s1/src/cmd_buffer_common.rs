// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/cmd_buffer_common.h` and `.cc`: the layout of
//! the commands in a command buffer.
//!
//! The commands are 32-bit entries, and the layout is the one that the C++
//! uses on little-endian platforms. The C++ `void*` cursor into the buffer is
//! an index of entries here. Each `set` function writes a command at an index
//! and returns the index after the command, or `None` if the command (and its
//! immediate data, for immediate commands) does not fit in the slice.

use std::mem::size_of;

/// `gpu::kCommandBufferEntrySize`: the size of one entry, in bytes.
pub const COMMAND_BUFFER_ENTRY_SIZE: usize = 4;

/// `GPU_COMMAND_BUFFER_ENTRY_ALIGNMENT`.
pub const GPU_COMMAND_BUFFER_ENTRY_ALIGNMENT: usize = 4;

/// `gpu::ComputeNumEntries`: the number of entries that hold `size_in_bytes`.
pub fn compute_num_entries(size_in_bytes: usize) -> u32 {
    size_in_bytes.div_ceil(size_of::<u32>()) as u32
}

/// `gpu::RoundSizeToMultipleOfEntries`: `size_in_bytes`, rounded up to whole
/// entries, in bytes.
pub fn round_size_to_multiple_of_entries(size_in_bytes: usize) -> usize {
    compute_num_entries(size_in_bytes) as usize * size_of::<u32>()
}

/// `CMD_FLAG_SET_TRACE_LEVEL`.
pub const fn cmd_flag_set_trace_level(level: u8) -> u8 {
    level & 3
}

/// `CMD_FLAG_GET_TRACE_LEVEL`.
pub const fn cmd_flag_get_trace_level(cmd_flags: u8) -> u8 {
    cmd_flags & 3
}

/// `gpu::cmd`: the common commands and their names.
pub mod cmd {
    /// `gpu::cmd::ArgFlags`: whether a command has a fixed size, or is followed
    /// by data of a size that the command sets.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum ArgFlags {
        /// `kFixed`.
        Fixed = 0x0,
        /// `kAtLeastN`.
        AtLeastN = 0x1,
    }

    /// `gpu::cmd::CommandId`. The values of the common commands are 0 to 7.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    #[repr(u32)]
    pub enum CommandId {
        /// `kNoop`.
        Noop = 0,
        /// `kSetToken`.
        SetToken = 1,
        /// `kSetBucketSize`.
        SetBucketSize = 2,
        /// `kSetBucketData`.
        SetBucketData = 3,
        /// `kSetBucketDataImmediate`.
        SetBucketDataImmediate = 4,
        /// `kGetBucketStart`.
        GetBucketStart = 5,
        /// `kGetBucketData`.
        GetBucketData = 6,
        /// `kInsertFenceSync`.
        InsertFenceSync = 7,
    }

    /// `gpu::cmd::kNumCommands`: the number of common commands.
    pub const NUM_COMMANDS: u32 = 8;

    /// `gpu::cmd::kLastCommonId`: the common commands use the IDs up to this one.
    pub const LAST_COMMON_ID: u32 = 255;

    /// `gpu::cmd::GetCommandName`. The names of the common commands, and
    /// `*unknown-command*` for any other ID.
    pub fn get_command_name(command_id: u32) -> &'static str {
        const NAMES: [&str; NUM_COMMANDS as usize] = [
            "Noop",
            "SetToken",
            "SetBucketSize",
            "SetBucketData",
            "SetBucketDataImmediate",
            "GetBucketStart",
            "GetBucketData",
            "InsertFenceSync",
        ];
        NAMES
            .get(command_id as usize)
            .filter(|_| command_id < NUM_COMMANDS)
            .copied()
            .unwrap_or("*unknown-command*")
    }
}

use cmd::{ArgFlags, CommandId};

/// `gpu::CommandHeader`: the first entry of every command. The C++ bit fields
/// are `size` (21 bits, in the low bits) and `command` (11 bits).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct CommandHeader {
    bits: u32,
}

const SIZE_MASK: u32 = (1 << 21) - 1;

impl CommandHeader {
    /// `CommandHeader::kMaxSize`: the largest size that a header holds.
    pub const MAX_SIZE: i32 = (1 << 21) - 1;

    /// The header as one entry.
    pub fn bits(&self) -> u32 {
        self.bits
    }

    /// `size`: the size of the command, in entries.
    pub fn size(&self) -> u32 {
        self.bits & SIZE_MASK
    }

    /// `command`: the ID of the command.
    pub fn command(&self) -> u32 {
        self.bits >> 21
    }

    /// `Init(command, size)`. The values keep only the bits of their fields.
    ///
    /// # Panics
    ///
    /// Debug builds check that `size` is at most [`Self::MAX_SIZE`].
    pub fn init(&mut self, command: u32, size: i32) {
        debug_assert!(size <= Self::MAX_SIZE, "the command is too big");
        self.bits = ((command & 0x7ff) << 21) | ((size as u32) & SIZE_MASK);
    }

    /// `SetCmd<T>()`: sets the header of a fixed size command.
    pub fn set_cmd<T: Command>(&mut self) {
        assert!(
            T::ARG_FLAGS == ArgFlags::Fixed,
            "T::kArgFlags should equal cmd::kFixed"
        );
        self.init(T::CMD_ID as u32, compute_num_entries(size_of::<T>()) as i32);
    }

    /// `SetCmdBySize<T>(size_of_data_in_bytes)`: sets the header of a command
    /// that is followed by data of the given size.
    pub fn set_cmd_by_size<T: Command>(&mut self, size_of_data_in_bytes: u32) {
        assert!(
            T::ARG_FLAGS == ArgFlags::AtLeastN,
            "T::kArgFlags should equal cmd::kAtLeastN"
        );
        let total = size_of::<T>().wrapping_add(size_of_data_in_bytes as usize);
        self.init(T::CMD_ID as u32, compute_num_entries(total) as i32);
    }

    /// `SetCmdByTotalSize<T>(size_in_bytes)`: sets the header of a command whose
    /// total size, with its data, is `size_in_bytes`.
    ///
    /// # Panics
    ///
    /// Debug builds check that `size_in_bytes` is not less than the size of `T`.
    pub fn set_cmd_by_total_size<T: Command>(&mut self, size_in_bytes: u32) {
        assert!(
            T::ARG_FLAGS == ArgFlags::AtLeastN,
            "T::kArgFlags should equal cmd::kAtLeastN"
        );
        debug_assert!(size_in_bytes as usize >= size_of::<T>());
        self.init(
            T::CMD_ID as u32,
            compute_num_entries(size_in_bytes as usize) as i32,
        );
    }

    /// `FromVolatile`: a copy of the header. The C++ copies a volatile header
    /// from shared memory. A Rust copy is a plain copy.
    pub fn from_volatile(other: &Self) -> Self {
        *other
    }
}

const _: () = assert!(size_of::<CommandHeader>() == 4);

/// `gpu::CommandBufferEntry`: one 32-bit entry of a command buffer. The C++
/// union is read through its four views, which the accessors below give.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct CommandBufferEntry {
    bits: u32,
}

impl CommandBufferEntry {
    /// An entry with the given bits.
    pub const fn from_uint32(value: u32) -> Self {
        Self { bits: value }
    }

    /// An entry that holds `value` as a signed number.
    pub const fn from_int32(value: i32) -> Self {
        Self { bits: value as u32 }
    }

    /// An entry that holds a float.
    pub fn from_float(value: f32) -> Self {
        Self {
            bits: value.to_bits(),
        }
    }

    /// An entry that holds a command header.
    pub fn from_header(value: CommandHeader) -> Self {
        Self { bits: value.bits() }
    }

    /// `value_header`.
    pub fn value_header(&self) -> CommandHeader {
        CommandHeader { bits: self.bits }
    }

    /// `value_uint32`.
    pub fn value_uint32(&self) -> u32 {
        self.bits
    }

    /// `value_int32`.
    pub fn value_int32(&self) -> i32 {
        self.bits as i32
    }

    /// `value_float`.
    pub fn value_float(&self) -> f32 {
        f32::from_bits(self.bits)
    }
}

const _: () = assert!(size_of::<CommandBufferEntry>() == COMMAND_BUFFER_ENTRY_SIZE);

/// `gpu::ImmediateDataAddress`: the index of the data after a command. The
/// command is at `cmd`.
pub fn immediate_data_address<T: Command>(cmd: usize) -> usize {
    assert!(
        T::ARG_FLAGS == ArgFlags::AtLeastN,
        "T::kArgFlags should equal cmd::kAtLeastN"
    );
    cmd + size_of::<T>() / COMMAND_BUFFER_ENTRY_SIZE
}

/// `gpu::NextCmdAddress`: the index after a fixed size command at `cmd`.
pub fn next_cmd_address<T: Command>(cmd: usize) -> usize {
    assert!(
        T::ARG_FLAGS == ArgFlags::Fixed,
        "T::kArgFlags should equal cmd::kFixed"
    );
    cmd + size_of::<T>() / COMMAND_BUFFER_ENTRY_SIZE
}

/// `gpu::NextImmediateCmdAddress`: the index after an immediate command at
/// `cmd` that is followed by `size_of_data_in_bytes` bytes of data.
pub fn next_immediate_cmd_address<T: Command>(cmd: usize, size_of_data_in_bytes: u32) -> usize {
    assert!(
        T::ARG_FLAGS == ArgFlags::AtLeastN,
        "T::kArgFlags should equal cmd::kAtLeastN"
    );
    cmd + size_of::<T>() / COMMAND_BUFFER_ENTRY_SIZE
        + compute_num_entries(size_of_data_in_bytes as usize) as usize
}

/// `gpu::NextImmediateCmdAddressTotalSize`: the index after an immediate command
/// at `cmd` whose total size, with its data, is `total_size_in_bytes`.
///
/// # Panics
///
/// Debug builds check that `total_size_in_bytes` is not less than the size of `T`.
pub fn next_immediate_cmd_address_total_size<T: Command>(
    cmd: usize,
    total_size_in_bytes: u32,
) -> usize {
    assert!(
        T::ARG_FLAGS == ArgFlags::AtLeastN,
        "T::kArgFlags should equal cmd::kAtLeastN"
    );
    debug_assert!(total_size_in_bytes as usize >= size_of::<T>());
    cmd + compute_num_entries(total_size_in_bytes as usize) as usize
}

/// A command of the common set. `CMD_ID`, `ARG_FLAGS` and `CMD_FLAGS` are the
/// static members of the C++ command structs.
pub trait Command: Sized {
    /// `kCmdId`.
    const CMD_ID: CommandId;
    /// `kArgFlags`.
    const ARG_FLAGS: ArgFlags;
    /// `cmd_flags`: the trace level, in the low bits.
    const CMD_FLAGS: u8;
}

/// Writes `words` at `at`, and returns the index after them. Returns `None` if
/// they do not fit.
fn store<const N: usize>(
    buffer: &mut [CommandBufferEntry],
    at: usize,
    words: [u32; N],
) -> Option<usize> {
    let end = at.checked_add(N)?;
    let destination = buffer.get_mut(at..end)?;
    for (entry, word) in destination.iter_mut().zip(words) {
        *entry = CommandBufferEntry::from_uint32(word);
    }
    Some(end)
}

/// `gpu::cmd::Noop`: skips `skip_count` entries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Noop {
    /// The header of the command.
    pub header: CommandHeader,
}

impl Command for Noop {
    const CMD_ID: CommandId = CommandId::Noop;
    const ARG_FLAGS: ArgFlags = ArgFlags::AtLeastN;
    const CMD_FLAGS: u8 = cmd_flag_set_trace_level(3);
}

impl Noop {
    /// `SetHeader(skip_count)`.
    ///
    /// # Panics
    ///
    /// Debug builds check that `skip_count` is not 0.
    pub fn set_header(&mut self, skip_count: u32) {
        debug_assert!(skip_count > 0);
        self.header.init(CommandId::Noop as u32, skip_count as i32);
    }

    /// `Init(skip_count)`.
    pub fn init(&mut self, skip_count: u32) {
        self.set_header(skip_count);
    }

    /// `Set(cmd, skip_count)`: writes the header at `cmd`. The skipped entries
    /// are not written. Returns the index after them.
    pub fn set(buffer: &mut [CommandBufferEntry], cmd: usize, skip_count: u32) -> Option<usize> {
        let mut command = Noop::default();
        command.init(skip_count);
        let next = next_immediate_cmd_address::<Noop>(cmd, skip_count.wrapping_mul(4));
        if next > buffer.len() {
            return None;
        }
        store(buffer, cmd, [command.header.bits()])?;
        Some(next)
    }
}

const _: () = assert!(size_of::<Noop>() == 4);

/// `gpu::cmd::SetToken`: sets the token that the reader reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct SetToken {
    /// The header of the command.
    pub header: CommandHeader,
    /// The token.
    pub token: u32,
}

impl Command for SetToken {
    const CMD_ID: CommandId = CommandId::SetToken;
    const ARG_FLAGS: ArgFlags = ArgFlags::Fixed;
    const CMD_FLAGS: u8 = cmd_flag_set_trace_level(3);
}

impl SetToken {
    /// `SetHeader()`.
    pub fn set_header(&mut self) {
        self.header.set_cmd::<Self>();
    }

    /// `Init(token)`.
    pub fn init(&mut self, token: u32) {
        self.set_header();
        self.token = token;
    }

    /// `Set(cmd, token)`: returns the index after the command.
    pub fn set(buffer: &mut [CommandBufferEntry], cmd: usize, token: u32) -> Option<usize> {
        let mut command = SetToken::default();
        command.init(token);
        store(buffer, cmd, [command.header.bits(), command.token])
    }
}

const _: () = assert!(size_of::<SetToken>() == 8);

/// `gpu::cmd::SetBucketSize`: sets the size of a bucket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct SetBucketSize {
    /// The header of the command.
    pub header: CommandHeader,
    /// The bucket.
    pub bucket_id: u32,
    /// The size of the bucket.
    pub size: u32,
}

impl Command for SetBucketSize {
    const CMD_ID: CommandId = CommandId::SetBucketSize;
    const ARG_FLAGS: ArgFlags = ArgFlags::Fixed;
    const CMD_FLAGS: u8 = cmd_flag_set_trace_level(3);
}

impl SetBucketSize {
    /// `SetHeader()`.
    pub fn set_header(&mut self) {
        self.header.set_cmd::<Self>();
    }

    /// `Init(bucket_id, size)`.
    pub fn init(&mut self, bucket_id: u32, size: u32) {
        self.set_header();
        self.bucket_id = bucket_id;
        self.size = size;
    }

    /// `Set(cmd, bucket_id, size)`.
    pub fn set(
        buffer: &mut [CommandBufferEntry],
        cmd: usize,
        bucket_id: u32,
        size: u32,
    ) -> Option<usize> {
        let mut command = SetBucketSize::default();
        command.init(bucket_id, size);
        store(
            buffer,
            cmd,
            [command.header.bits(), command.bucket_id, command.size],
        )
    }
}

const _: () = assert!(size_of::<SetBucketSize>() == 12);

/// `gpu::cmd::SetBucketData`: sets the data of a bucket, from shared memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct SetBucketData {
    /// The header of the command.
    pub header: CommandHeader,
    /// The bucket.
    pub bucket_id: u32,
    /// The offset in the bucket.
    pub offset: u32,
    /// The size of the data.
    pub size: u32,
    /// The ID of the shared memory that holds the data.
    pub shared_memory_id: u32,
    /// The offset of the data in the shared memory.
    pub shared_memory_offset: u32,
}

impl Command for SetBucketData {
    const CMD_ID: CommandId = CommandId::SetBucketData;
    const ARG_FLAGS: ArgFlags = ArgFlags::Fixed;
    const CMD_FLAGS: u8 = cmd_flag_set_trace_level(3);
}

impl SetBucketData {
    /// `SetHeader()`.
    pub fn set_header(&mut self) {
        self.header.set_cmd::<Self>();
    }

    /// `Init(...)`.
    pub fn init(
        &mut self,
        bucket_id: u32,
        offset: u32,
        size: u32,
        shared_memory_id: u32,
        shared_memory_offset: u32,
    ) {
        self.set_header();
        self.bucket_id = bucket_id;
        self.offset = offset;
        self.size = size;
        self.shared_memory_id = shared_memory_id;
        self.shared_memory_offset = shared_memory_offset;
    }

    /// `Set(cmd, ...)`.
    pub fn set(
        buffer: &mut [CommandBufferEntry],
        cmd: usize,
        bucket_id: u32,
        offset: u32,
        size: u32,
        shared_memory_id: u32,
        shared_memory_offset: u32,
    ) -> Option<usize> {
        let mut command = SetBucketData::default();
        command.init(
            bucket_id,
            offset,
            size,
            shared_memory_id,
            shared_memory_offset,
        );
        store(
            buffer,
            cmd,
            [
                command.header.bits(),
                command.bucket_id,
                command.offset,
                command.size,
                command.shared_memory_id,
                command.shared_memory_offset,
            ],
        )
    }
}

const _: () = assert!(size_of::<SetBucketData>() == 24);

/// `gpu::cmd::SetBucketDataImmediate`: sets the data of a bucket. The data
/// follows the command in the buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct SetBucketDataImmediate {
    /// The header of the command.
    pub header: CommandHeader,
    /// The bucket.
    pub bucket_id: u32,
    /// The offset in the bucket.
    pub offset: u32,
    /// The size of the data, in bytes.
    pub size: u32,
}

impl Command for SetBucketDataImmediate {
    const CMD_ID: CommandId = CommandId::SetBucketDataImmediate;
    const ARG_FLAGS: ArgFlags = ArgFlags::AtLeastN;
    const CMD_FLAGS: u8 = cmd_flag_set_trace_level(3);
}

impl SetBucketDataImmediate {
    /// `SetHeader(size)`.
    pub fn set_header(&mut self, size: u32) {
        self.header.set_cmd_by_size::<Self>(size);
    }

    /// `Init(bucket_id, offset, size)`.
    pub fn init(&mut self, bucket_id: u32, offset: u32, size: u32) {
        self.set_header(size);
        self.bucket_id = bucket_id;
        self.offset = offset;
        self.size = size;
    }

    /// `Set(cmd, bucket_id, offset, size)`: writes the command, and returns the
    /// index after its data. The data is not written. `None` if the command or
    /// its data does not fit.
    pub fn set(
        buffer: &mut [CommandBufferEntry],
        cmd: usize,
        bucket_id: u32,
        offset: u32,
        size: u32,
    ) -> Option<usize> {
        let mut command = SetBucketDataImmediate::default();
        command.init(bucket_id, offset, size);
        let next = next_immediate_cmd_address::<Self>(cmd, size);
        if next > buffer.len() {
            return None;
        }
        store(
            buffer,
            cmd,
            [
                command.header.bits(),
                command.bucket_id,
                command.offset,
                command.size,
            ],
        )?;
        Some(next)
    }
}

const _: () = assert!(size_of::<SetBucketDataImmediate>() == 16);

/// `gpu::cmd::GetBucketStart::Result`: the result of `GetBucketStart`.
pub type GetBucketStartResult = u32;

/// `gpu::cmd::GetBucketStart`: starts reading a bucket into shared memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct GetBucketStart {
    /// The header of the command.
    pub header: CommandHeader,
    /// The bucket.
    pub bucket_id: u32,
    /// The ID of the shared memory for the result.
    pub result_memory_id: u32,
    /// The offset of the result in its shared memory.
    pub result_memory_offset: u32,
    /// The size of the shared memory for the data.
    pub data_memory_size: u32,
    /// The ID of the shared memory for the data.
    pub data_memory_id: u32,
    /// The offset of the data in its shared memory.
    pub data_memory_offset: u32,
}

impl Command for GetBucketStart {
    const CMD_ID: CommandId = CommandId::GetBucketStart;
    const ARG_FLAGS: ArgFlags = ArgFlags::Fixed;
    const CMD_FLAGS: u8 = cmd_flag_set_trace_level(3);
}

impl GetBucketStart {
    /// `SetHeader()`.
    pub fn set_header(&mut self) {
        self.header.set_cmd::<Self>();
    }

    /// `Init(...)`.
    #[allow(clippy::too_many_arguments)]
    pub fn init(
        &mut self,
        bucket_id: u32,
        result_memory_id: u32,
        result_memory_offset: u32,
        data_memory_size: u32,
        data_memory_id: u32,
        data_memory_offset: u32,
    ) {
        self.set_header();
        self.bucket_id = bucket_id;
        self.result_memory_id = result_memory_id;
        self.result_memory_offset = result_memory_offset;
        self.data_memory_size = data_memory_size;
        self.data_memory_id = data_memory_id;
        self.data_memory_offset = data_memory_offset;
    }

    /// `Set(cmd, ...)`.
    #[allow(clippy::too_many_arguments)]
    pub fn set(
        buffer: &mut [CommandBufferEntry],
        cmd: usize,
        bucket_id: u32,
        result_memory_id: u32,
        result_memory_offset: u32,
        data_memory_size: u32,
        data_memory_id: u32,
        data_memory_offset: u32,
    ) -> Option<usize> {
        let mut command = GetBucketStart::default();
        command.init(
            bucket_id,
            result_memory_id,
            result_memory_offset,
            data_memory_size,
            data_memory_id,
            data_memory_offset,
        );
        store(
            buffer,
            cmd,
            [
                command.header.bits(),
                command.bucket_id,
                command.result_memory_id,
                command.result_memory_offset,
                command.data_memory_size,
                command.data_memory_id,
                command.data_memory_offset,
            ],
        )
    }
}

const _: () = assert!(size_of::<GetBucketStart>() == 28);

/// `gpu::cmd::GetBucketData`: reads the data of a bucket into shared memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct GetBucketData {
    /// The header of the command.
    pub header: CommandHeader,
    /// The bucket.
    pub bucket_id: u32,
    /// The offset in the bucket.
    pub offset: u32,
    /// The size of the data.
    pub size: u32,
    /// The ID of the shared memory that receives the data.
    pub shared_memory_id: u32,
    /// The offset in the shared memory.
    pub shared_memory_offset: u32,
}

impl Command for GetBucketData {
    const CMD_ID: CommandId = CommandId::GetBucketData;
    const ARG_FLAGS: ArgFlags = ArgFlags::Fixed;
    const CMD_FLAGS: u8 = cmd_flag_set_trace_level(3);
}

impl GetBucketData {
    /// `SetHeader()`.
    pub fn set_header(&mut self) {
        self.header.set_cmd::<Self>();
    }

    /// `Init(...)`.
    pub fn init(
        &mut self,
        bucket_id: u32,
        offset: u32,
        size: u32,
        shared_memory_id: u32,
        shared_memory_offset: u32,
    ) {
        self.set_header();
        self.bucket_id = bucket_id;
        self.offset = offset;
        self.size = size;
        self.shared_memory_id = shared_memory_id;
        self.shared_memory_offset = shared_memory_offset;
    }

    /// `Set(cmd, ...)`.
    pub fn set(
        buffer: &mut [CommandBufferEntry],
        cmd: usize,
        bucket_id: u32,
        offset: u32,
        size: u32,
        shared_memory_id: u32,
        shared_memory_offset: u32,
    ) -> Option<usize> {
        let mut command = GetBucketData::default();
        command.init(
            bucket_id,
            offset,
            size,
            shared_memory_id,
            shared_memory_offset,
        );
        store(
            buffer,
            cmd,
            [
                command.header.bits(),
                command.bucket_id,
                command.offset,
                command.size,
                command.shared_memory_id,
                command.shared_memory_offset,
            ],
        )
    }
}

const _: () = assert!(size_of::<GetBucketData>() == 24);

/// `gpu::cmd::InsertFenceSync`: adds a fence, which the release count reports
/// when the GPU has passed it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct InsertFenceSync {
    /// The header of the command.
    pub header: CommandHeader,
    /// The low 32 bits of the release count.
    pub release_count_0: u32,
    /// The high 32 bits of the release count.
    pub release_count_1: u32,
}

impl Command for InsertFenceSync {
    const CMD_ID: CommandId = CommandId::InsertFenceSync;
    const ARG_FLAGS: ArgFlags = ArgFlags::Fixed;
    const CMD_FLAGS: u8 = cmd_flag_set_trace_level(1);
}

impl InsertFenceSync {
    /// `SetHeader()`.
    pub fn set_header(&mut self) {
        self.header.set_cmd::<Self>();
    }

    /// `Init(release_count)`.
    pub fn init(&mut self, release_count: u64) {
        self.set_header();
        self.release_count_0 = (release_count & 0xFFFF_FFFF) as u32;
        self.release_count_1 = ((release_count >> 32) & 0xFFFF_FFFF) as u32;
    }

    /// `Set(cmd, release_count)`.
    pub fn set(buffer: &mut [CommandBufferEntry], cmd: usize, release_count: u64) -> Option<usize> {
        let mut command = InsertFenceSync::default();
        command.init(release_count);
        store(
            buffer,
            cmd,
            [
                command.header.bits(),
                command.release_count_0,
                command.release_count_1,
            ],
        )
    }

    /// `release_count()`: the 64-bit release count.
    pub fn release_count(&self) -> u64 {
        (u64::from(self.release_count_1) << 32) + u64::from(self.release_count_0)
    }
}

const _: () = assert!(size_of::<InsertFenceSync>() == 12);

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    fn entries(words: &[u32]) -> Vec<CommandBufferEntry> {
        words
            .iter()
            .map(|w| CommandBufferEntry::from_uint32(*w))
            .collect()
    }

    fn bits(buffer: &[CommandBufferEntry]) -> Vec<u32> {
        buffer.iter().map(|e| e.value_uint32()).collect()
    }

    #[test]
    fn header_packs_size_and_command() {
        let mut header = CommandHeader::default();
        header.init(3, 5);
        assert_eq!(header.size(), 5);
        assert_eq!(header.command(), 3);
        assert_eq!(header.bits(), (3 << 21) | 5);
        // A negative size keeps only the low 21 bits.
        header.init(0, -1);
        assert_eq!(header.size(), SIZE_MASK);
        assert_eq!(header.command(), 0);
    }

    #[test]
    fn sizes_round_up_to_entries() {
        assert_eq!(compute_num_entries(0), 0);
        assert_eq!(compute_num_entries(1), 1);
        assert_eq!(compute_num_entries(4), 1);
        assert_eq!(compute_num_entries(5), 2);
        assert_eq!(round_size_to_multiple_of_entries(5), 8);
        assert_eq!(round_size_to_multiple_of_entries(8), 8);
    }

    #[test]
    fn command_names() {
        assert_eq!(cmd::get_command_name(0), "Noop");
        assert_eq!(cmd::get_command_name(7), "InsertFenceSync");
        assert_eq!(cmd::get_command_name(8), "*unknown-command*");
        assert_eq!(cmd::get_command_name(300), "*unknown-command*");
    }

    #[test]
    fn trace_level_flags() {
        assert_eq!(cmd_flag_set_trace_level(7), 3);
        assert_eq!(cmd_flag_get_trace_level(6), 2);
        assert_eq!(InsertFenceSync::CMD_FLAGS, 1);
    }

    #[test]
    fn entry_views_read_the_same_bits() {
        let entry = CommandBufferEntry::from_float(1.5);
        assert_eq!(entry.value_uint32(), 1.5f32.to_bits());
        assert_eq!(entry.value_float(), 1.5);
        assert_eq!(
            CommandBufferEntry::from_int32(-2).value_uint32(),
            0xffff_fffe
        );
        assert_eq!(CommandBufferEntry::from_int32(-2).value_int32(), -2);
        let header = CommandHeader::from_volatile(&entry.value_header());
        assert_eq!(header.bits(), entry.value_uint32());
    }

    #[test]
    fn set_token_writes_header_and_token() {
        let mut buffer = entries(&[0; 4]);
        assert_eq!(SetToken::set(&mut buffer, 1, 77), Some(3));
        assert_eq!(buffer[1].value_header().command(), 1);
        assert_eq!(buffer[1].value_header().size(), 2);
        assert_eq!(buffer[2].value_uint32(), 77);
        assert_eq!(buffer[0].value_uint32(), 0);
        assert_eq!(buffer[3].value_uint32(), 0);
        // Does not fit.
        assert_eq!(SetToken::set(&mut buffer, 3, 1), None);
    }

    #[test]
    fn noop_skips_entries_without_writing_them() {
        let mut buffer = entries(&[9; 5]);
        assert_eq!(Noop::set(&mut buffer, 0, 3), Some(4));
        assert_eq!(buffer[0].value_header().command(), 0);
        assert_eq!(buffer[0].value_header().size(), 3);
        assert_eq!(bits(&buffer[1..]), vec![9, 9, 9, 9]);
        // The skipped entries must fit.
        assert_eq!(Noop::set(&mut buffer, 3, 3), None);
    }

    #[test]
    fn immediate_commands_leave_room_for_data() {
        let mut buffer = entries(&[0; 8]);
        // 5 bytes of data take 2 entries after the 4 entry command.
        assert_eq!(
            SetBucketDataImmediate::set(&mut buffer, 0, 1, 2, 5),
            Some(6)
        );
        assert_eq!(buffer[0].value_header().size(), 6);
        assert_eq!(buffer[1].value_uint32(), 1);
        assert_eq!(buffer[3].value_uint32(), 5);
        assert_eq!(SetBucketDataImmediate::set(&mut buffer, 4, 1, 2, 20), None);
        assert_eq!(immediate_data_address::<SetBucketDataImmediate>(0), 4);
        assert_eq!(
            next_immediate_cmd_address_total_size::<SetBucketDataImmediate>(0, 20),
            5
        );
    }

    #[test]
    fn insert_fence_sync_splits_the_release_count() {
        let mut buffer = entries(&[0; 3]);
        let release_count = (5u64 << 32) | 0x1234_5678;
        assert_eq!(InsertFenceSync::set(&mut buffer, 0, release_count), Some(3));
        assert_eq!(buffer[1].value_uint32(), 0x1234_5678);
        assert_eq!(buffer[2].value_uint32(), 5);
        let mut command = InsertFenceSync::default();
        command.init(release_count);
        assert_eq!(command.release_count(), release_count);
    }

    #[test]
    fn bucket_and_buffer_commands_write_their_fields() {
        let mut buffer = entries(&[0; 40]);
        assert_eq!(SetBucketSize::set(&mut buffer, 0, 4, 8), Some(3));
        assert_eq!(bits(&buffer[..3])[1..], [4, 8]);
        assert_eq!(
            GetBucketStart::set(&mut buffer, 3, 1, 2, 3, 4, 5, 6),
            Some(10)
        );
        assert_eq!(bits(&buffer[3..10])[1..], [1, 2, 3, 4, 5, 6]);
        assert_eq!(GetBucketData::set(&mut buffer, 10, 1, 2, 3, 4, 5), Some(16));
        assert_eq!(SetBucketData::set(&mut buffer, 16, 1, 2, 3, 4, 5), Some(22));
        assert_eq!(bits(&buffer[16..22])[1..], [1, 2, 3, 4, 5]);
    }

    #[test]
    fn layouts_match_the_c_structs() {
        assert_eq!(size_of::<Noop>(), 4);
        assert_eq!(size_of::<SetToken>(), 8);
        assert_eq!(offset_of!(SetToken, token), 4);
        assert_eq!(size_of::<SetBucketSize>(), 12);
        assert_eq!(offset_of!(SetBucketSize, size), 8);
        assert_eq!(size_of::<SetBucketData>(), 24);
        assert_eq!(offset_of!(SetBucketData, shared_memory_offset), 20);
        assert_eq!(size_of::<SetBucketDataImmediate>(), 16);
        assert_eq!(offset_of!(SetBucketDataImmediate, size), 12);
        assert_eq!(size_of::<GetBucketStart>(), 28);
        assert_eq!(offset_of!(GetBucketStart, data_memory_offset), 24);
        assert_eq!(size_of::<GetBucketData>(), 24);
        assert_eq!(offset_of!(GetBucketData, shared_memory_id), 16);
        assert_eq!(size_of::<InsertFenceSync>(), 12);
        assert_eq!(offset_of!(InsertFenceSync, release_count_1), 8);
    }
}
