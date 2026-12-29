// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/cmd_buffer_helper.h` and `.cc`: the command
//! buffer helper. It manages the ring buffer of commands, the put and get
//! offsets, and the tokens that tell when commands have run.
//!
//! The C++ helper keeps a raw pointer to the command buffer. Here the helper
//! owns it as a boxed [`CommandBuffer`], and the tests reach it through the
//! state that the fake shares. Offsets are indices of 32-bit entries, as in the
//! C++. Commands are written into the ring buffer through its atomic words.

use std::cmp::min;
use std::mem::size_of;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpu_command_buffer_s1::buffer::{get_buffer_guid_for_tracing, Buffer};
use gpu_command_buffer_s1::cmd_buffer_common::cmd::ArgFlags;
use gpu_command_buffer_s1::cmd_buffer_common::{
    compute_num_entries, immediate_data_address, Command, CommandBufferEntry, CommandHeader,
    GetBucketData, GetBucketStart, InsertFenceSync, Noop, SetBucketData, SetBucketDataImmediate,
    SetBucketSize, SetToken, COMMAND_BUFFER_ENTRY_SIZE,
};
use gpu_command_buffer_s1::command_buffer::{CommandBuffer, State};
use gpu_command_buffer_s1::constants::error::{is_error, ContextLostReason};
use gpu_command_buffer_s1::constants::TransferBufferAllocationOption;
use gpu_command_buffer_s1::context_result::ContextResult;
use third_party_api::crypto::Digest;

use crate::memory_dump::{MemoryDumpArgs, ProcessMemoryDump, NAME_SIZE, UNITS_BYTES};

/// `kCommandsPerFlushCheck`: the number of commands between two checks of
/// the time since the last flush.
pub const COMMANDS_PER_FLUSH_CHECK: i32 = 100;

/// `kPeriodicFlushDelayInMicroseconds`.
pub const PERIODIC_FLUSH_DELAY_IN_MICROSECONDS: u64 = 500;

/// `kAutoFlushSmall`: 1/16 of the buffer.
pub const AUTO_FLUSH_SMALL: i32 = 16;

/// `kAutoFlushBig`: 1/2 of the buffer.
pub const AUTO_FLUSH_BIG: i32 = 2;

/// Command buffer helper class. It allocates the ring buffer, gives it to the
/// command buffer, and lets the user add commands, while it keeps put and get
/// in step. Tokens tell when the commands before them have run:
///
/// ```text
/// helper.add_command(...);
/// let token = helper.insert_token();
/// helper.add_command(...);
/// helper.wait_for_token(token);  // returns once the commands before it ran.
/// ```
pub struct CommandBufferHelper {
    command_buffer: Box<dyn CommandBuffer>,
    ring_buffer_id: i32,
    ring_buffer_size: u32,
    ring_buffer: Option<Rc<Buffer>>,
    total_entry_count: i32,
    immediate_entry_count: i32,
    token: i32,
    put: i32,
    cached_last_token_read: i32,
    cached_get_offset: i32,
    set_get_buffer_count: u32,
    service_on_old_buffer: bool,
    commands_issued: i32,
    usable: bool,
    context_lost: bool,
    flush_automatically: bool,
    last_flush_put: i32,
    last_ordering_barrier_put: i32,
    last_flush_time: Option<Instant>,
    flush_generation: u32,
}

/// The entries of a command that has `T`'s fixed part and `extra_bytes` of
/// immediate data.
fn entries_for<T: Command>(extra_bytes: usize) -> usize {
    compute_num_entries(size_of::<T>() + extra_bytes) as usize
}

/// The number of entries of the fixed part of `T`.
fn fixed_entries<T: Command>() -> usize {
    size_of::<T>() / COMMAND_BUFFER_ENTRY_SIZE
}

impl CommandBufferHelper {
    /// `CommandBufferHelper(command_buffer)`.
    pub fn new(command_buffer: Box<dyn CommandBuffer>) -> Self {
        Self {
            command_buffer,
            ring_buffer_id: -1,
            ring_buffer_size: 0,
            ring_buffer: None,
            total_entry_count: 0,
            immediate_entry_count: 0,
            token: 0,
            put: 0,
            cached_last_token_read: 0,
            cached_get_offset: 0,
            set_get_buffer_count: 0,
            service_on_old_buffer: false,
            commands_issued: 0,
            usable: true,
            context_lost: false,
            flush_automatically: true,
            last_flush_put: 0,
            last_ordering_barrier_put: 0,
            last_flush_time: None,
            flush_generation: 0,
        }
    }

    /// `Initialize(ring_buffer_size)`. The C++ logs an error when it fails; it
    /// is not ported.
    pub fn initialize(&mut self, ring_buffer_size: u32) -> ContextResult {
        self.ring_buffer_size = ring_buffer_size;
        if !self.allocate_ring_buffer() {
            // This would fail if CreateTransferBuffer fails, which will not fail
            // for transient reasons such as context loss.
            return ContextResult::FatalFailure;
        }
        ContextResult::Success
    }

    /// `SetAutomaticFlushes(enabled)`. Defaults to true.
    pub fn set_automatic_flushes(&mut self, enabled: bool) {
        self.flush_automatically = enabled;
        self.calc_immediate_entries(0);
    }

    /// `IsContextLost()`.
    pub fn is_context_lost(&mut self) -> bool {
        if !self.context_lost {
            let state = self.command_buffer.get_last_state();
            self.context_lost = is_error(state.error);
        }
        self.context_lost
    }

    /// `command_buffer()`: the command buffer that the helper drives.
    pub fn command_buffer(&mut self) -> &mut dyn CommandBuffer {
        self.command_buffer.as_mut()
    }

    /// `get_ring_buffer()`. The C++ returns a `scoped_refptr`, which may be
    /// null.
    pub fn get_ring_buffer(&self) -> Option<Rc<Buffer>> {
        self.ring_buffer.clone()
    }

    /// `get_ring_buffer_id()`.
    pub fn get_ring_buffer_id(&self) -> i32 {
        self.ring_buffer_id
    }

    /// `flush_generation()`.
    pub fn flush_generation(&self) -> u32 {
        self.flush_generation
    }

    /// `HaveRingBuffer()`.
    pub fn have_ring_buffer(&self) -> bool {
        let have_ring_buffer = self.ring_buffer.is_some();
        debug_assert!(self.usable() || !have_ring_buffer);
        have_ring_buffer
    }

    /// `usable()`.
    pub fn usable(&self) -> bool {
        self.usable
    }

    /// `FreeRingBuffer()`.
    pub fn free_ring_buffer(&mut self) {
        if self.have_ring_buffer() {
            self.ordering_barrier();
            self.command_buffer
                .destroy_transfer_buffer(self.ring_buffer_id);
            // SetGetBuffer is an IPC, so previous work needs to be flushed first.
            self.flush();
            self.set_get_buffer(-1, None);
        }
    }

    /// `Flush()`: asynchronously sets the put pointer, so that the service sees
    /// all the pending commands.
    pub fn flush(&mut self) {
        // Wrap put_ before flush.
        if self.put == self.total_entry_count {
            self.put = 0;
        }
        if self.have_ring_buffer() {
            self.last_flush_time = Some(Instant::now());
            self.last_flush_put = self.put;
            self.last_ordering_barrier_put = self.put;
            self.command_buffer.flush(self.put);
            self.flush_generation = self.flush_generation.wrapping_add(1);
            self.calc_immediate_entries(0);
        }
    }

    /// `FlushLazy()`: flushes if the put pointer moved since the last flush.
    pub fn flush_lazy(&mut self) {
        if self.put == self.last_flush_put && self.put == self.last_ordering_barrier_put {
            return;
        }
        self.flush();
    }

    /// `OrderingBarrier()`: commands up to put run before the commands of other
    /// command buffers that share a channel.
    pub fn ordering_barrier(&mut self) {
        // Wrap put_ before setting the barrier.
        if self.put == self.total_entry_count {
            self.put = 0;
        }
        if self.have_ring_buffer() {
            self.last_ordering_barrier_put = self.put;
            self.command_buffer.ordering_barrier(self.put);
            self.flush_generation = self.flush_generation.wrapping_add(1);
            self.calc_immediate_entries(0);
        }
    }

    /// `Finish()`: flushes, then waits until all the commands have run. Returns
    /// false if the service has disconnected.
    pub fn finish(&mut self) -> bool {
        // If there is no work just exit.
        if self.put == self.cached_get_offset && !self.service_on_old_buffer {
            return !self.context_lost;
        }
        self.flush_lazy();
        if !self.wait_for_get_offset_in_range(self.put, self.put) {
            return false;
        }
        debug_assert_eq!(self.cached_get_offset, self.put);
        self.calc_immediate_entries(0);
        true
    }

    /// `WaitForAvailableEntries(count)`: waits until `count` contiguous entries
    /// are free. It may wrap the buffer, adding noops, and so change put. On an
    /// error it returns early, and the space may not be there.
    pub fn wait_for_available_entries(&mut self, count: i32) {
        if !self.allocate_ring_buffer() {
            return;
        }
        debug_assert!(self.have_ring_buffer());
        if self.put + count > self.total_entry_count {
            // There's not enough room between the current put and the end of the
            // buffer, so we need to wrap. Noops fill the buffer up to its end, but
            // get must wrap first: it must be 1 or more, since put wraps to 0.
            debug_assert!(1 <= self.put);
            let mut curr_get = self.cached_get_offset;
            if curr_get > self.put || curr_get == 0 {
                self.flush_lazy();
                if !self.wait_for_get_offset_in_range(1, self.put) {
                    return;
                }
                curr_get = self.cached_get_offset;
                debug_assert!(curr_get <= self.put);
                debug_assert_ne!(0, curr_get);
            }
            // Insert Noops to fill out the buffer.
            let mut num_entries = self.total_entry_count - self.put;
            while num_entries > 0 {
                let num_to_skip = min(CommandHeader::MAX_SIZE, num_entries);
                let mut noop = Noop::default();
                noop.init(num_to_skip as u32);
                self.write_entries(
                    self.put as usize,
                    &[CommandBufferEntry::from_header(noop.header)],
                );
                self.put += num_to_skip;
                num_entries -= num_to_skip;
            }
            self.put = 0;
        }

        // Try to get `count` entries without flushing.
        self.calc_immediate_entries(count);
        if self.immediate_entry_count < count {
            // Update cached_get_offset_ and try again.
            let state = self.command_buffer.get_last_state();
            self.update_cached_state(&state);
            self.calc_immediate_entries(count);
        }
        if self.immediate_entry_count < count {
            // Try again with a shallow Flush(). Flush can change the immediate
            // count because of the auto flush logic.
            self.flush_lazy();
            self.calc_immediate_entries(count);
            if self.immediate_entry_count < count {
                // The buffer is full. Wait for entries.
                if !self.wait_for_get_offset_in_range(
                    (self.put + count + 1) % self.total_entry_count,
                    self.put,
                ) {
                    return;
                }
                self.calc_immediate_entries(count);
                if self.immediate_entry_count < count {
                    // Tell the command buffer to signal a lost context to the higher
                    // levels, free the ring buffer and lose the context.
                    self.command_buffer
                        .force_lost_context(ContextLostReason::Guilty);
                    self.free_ring_buffer();
                    self.usable = false;
                    self.context_lost = true;
                }
            }
        }
    }

    /// `InsertToken()`: inserts a new token. Tokens count up as 31-bit integers,
    /// and a negative value is never used. The token wraps about once in 2^31
    /// tokens, and then the helper finishes, so that old tokens have passed.
    /// If the command cannot be allocated, the token does not change.
    pub fn insert_token(&mut self) -> i32 {
        if let Some(at) = self.get_cmd_space::<SetToken>() {
            self.token = self.token.wrapping_add(1) & 0x7FFF_FFFF;
            let token = self.token as u32;
            self.emit(
                at,
                entries_for::<SetToken>(0),
                fixed_entries::<SetToken>(),
                |buffer| SetToken::set(buffer, 0, token),
            );
            if self.token == 0 {
                // We wrapped.
                let finished = self.finish();
                debug_assert!(!finished || self.cached_last_token_read == 0);
            }
        }
        self.token
    }

    /// `HasTokenPassed(token)`: true if the token has passed. It refreshes the
    /// cached state when needed.
    pub fn has_token_passed(&mut self, token: i32) -> bool {
        // If token_ wrapped around we Finish'd.
        if token > self.token {
            return true;
        }
        // Don't update state if we don't have to.
        if token <= self.cached_last_token_read {
            return true;
        }
        self.refresh_cached_token();
        token <= self.cached_last_token_read
    }

    /// `HasCachedTokenPassed(token)`: like `has_token_passed`, but it does not
    /// read the command buffer state.
    pub fn has_cached_token_passed(&self, token: i32) -> bool {
        if token > self.token {
            return true;
        }
        token <= self.cached_last_token_read
    }

    /// `RefreshCachedToken()`: updates the state of the latest passed token.
    pub fn refresh_cached_token(&mut self) {
        let last_state = self.command_buffer.get_last_state();
        self.update_cached_state(&last_state);
    }

    /// `WaitForToken(token)`: waits until the token has passed. It flushes
    /// first if it has to block.
    pub fn wait_for_token(&mut self, token: i32) {
        debug_assert!(token >= 0);
        if self.has_token_passed(token) {
            return;
        }
        self.flush_lazy();
        let state = self
            .command_buffer
            .wait_for_token_in_range(token, self.token);
        self.update_cached_state(&state);
    }

    /// `GetSpace(entries)`: reserves `entries` entries and returns the index of
    /// the first one. It waits for the space if needed. Returns `None` when
    /// there is no room.
    pub fn get_space(&mut self, entries: i32) -> Option<usize> {
        if self.count_command_and_check() {
            self.periodic_flush_check();
        }

        // Test for immediate entries.
        if entries > self.immediate_entry_count {
            self.wait_for_available_entries(entries);
            if entries > self.immediate_entry_count {
                return None;
            }
        }
        debug_assert!(entries <= self.immediate_entry_count);

        // Allocate space and advance put.
        let space = self.put as usize;
        self.put += entries;
        self.immediate_entry_count -= entries;
        debug_assert!(self.put <= self.total_entry_count);
        Some(space)
    }

    /// `GetCmdSpace<T>()`: room for a fixed-size command `T`.
    pub fn get_cmd_space<T: Command>(&mut self) -> Option<usize> {
        assert!(
            T::ARG_FLAGS == ArgFlags::Fixed,
            "T::kArgFlags should equal cmd::kFixed"
        );
        let space_needed = entries_for::<T>(0) as i32;
        self.get_space(space_needed)
    }

    /// `GetImmediateCmdSpace<T>(data_space)`: room for an immediate command `T`
    /// with `data_space` bytes of data.
    pub fn get_immediate_cmd_space<T: Command>(&mut self, data_space: usize) -> Option<usize> {
        assert!(
            T::ARG_FLAGS == ArgFlags::AtLeastN,
            "T::kArgFlags should equal cmd::kAtLeastN"
        );
        let space_needed = entries_for::<T>(data_space) as i32;
        self.get_space(space_needed)
    }

    /// `GetImmediateCmdSpaceTotalSize<T>(total_space)`: room for `total_space`
    /// bytes in all, header included.
    pub fn get_immediate_cmd_space_total_size<T: Command>(
        &mut self,
        total_space: usize,
    ) -> Option<usize> {
        assert!(
            T::ARG_FLAGS == ArgFlags::AtLeastN,
            "T::kArgFlags should equal cmd::kAtLeastN"
        );
        let space_needed = compute_num_entries(total_space) as i32;
        self.get_space(space_needed)
    }

    /// `Noop(skip_count)`: a noop that takes `skip_count` entries, header
    /// included.
    pub fn noop(&mut self, skip_count: u32) {
        debug_assert!(skip_count > 0);
        let Some(at) = self.get_space(skip_count as i32) else {
            return;
        };
        let mut command = Noop::default();
        command.init(skip_count);
        // Only the header is written. The other entries are skipped.
        self.write_entries(at, &[CommandBufferEntry::from_header(command.header)]);
    }

    /// `SetToken(token)`.
    pub fn set_token(&mut self, token: u32) {
        if let Some(at) = self.get_cmd_space::<SetToken>() {
            self.emit(
                at,
                entries_for::<SetToken>(0),
                fixed_entries::<SetToken>(),
                |buffer| SetToken::set(buffer, 0, token),
            );
        }
    }

    /// `SetBucketSize(bucket_id, size)`.
    pub fn set_bucket_size(&mut self, bucket_id: u32, size: u32) {
        if let Some(at) = self.get_cmd_space::<SetBucketSize>() {
            self.emit(
                at,
                entries_for::<SetBucketSize>(0),
                fixed_entries::<SetBucketSize>(),
                |buffer| SetBucketSize::set(buffer, 0, bucket_id, size),
            );
        }
    }

    /// `SetBucketData(...)`.
    pub fn set_bucket_data(
        &mut self,
        bucket_id: u32,
        offset: u32,
        size: u32,
        shared_memory_id: u32,
        shared_memory_offset: u32,
    ) {
        if let Some(at) = self.get_cmd_space::<SetBucketData>() {
            self.emit(
                at,
                entries_for::<SetBucketData>(0),
                fixed_entries::<SetBucketData>(),
                |buffer| {
                    SetBucketData::set(
                        buffer,
                        0,
                        bucket_id,
                        offset,
                        size,
                        shared_memory_id,
                        shared_memory_offset,
                    )
                },
            );
        }
    }

    /// `SetBucketDataImmediate(bucket_id, offset, data, size)`: the data is
    /// copied after the header. The C++ copies `size` bytes from `data`, which
    /// must hold them; a shorter slice copies what it has.
    pub fn set_bucket_data_immediate(
        &mut self,
        bucket_id: u32,
        offset: u32,
        data: &[u8],
        size: u32,
    ) {
        debug_assert!(data.len() >= size as usize);
        let data_bytes = min(size as usize, data.len());
        if let Some(at) = self.get_immediate_cmd_space::<SetBucketDataImmediate>(size as usize) {
            self.emit(
                at,
                entries_for::<SetBucketDataImmediate>(size as usize),
                fixed_entries::<SetBucketDataImmediate>(),
                |buffer| SetBucketDataImmediate::set(buffer, 0, bucket_id, offset, size),
            );
            let data_at = immediate_data_address::<SetBucketDataImmediate>(at);
            self.write_bytes(data_at * COMMAND_BUFFER_ENTRY_SIZE, &data[..data_bytes]);
        }
    }

    /// `GetBucketStart(...)`.
    pub fn get_bucket_start(
        &mut self,
        bucket_id: u32,
        result_memory_id: u32,
        result_memory_offset: u32,
        data_memory_size: u32,
        data_memory_id: u32,
        data_memory_offset: u32,
    ) {
        if let Some(at) = self.get_cmd_space::<GetBucketStart>() {
            self.emit(
                at,
                entries_for::<GetBucketStart>(0),
                fixed_entries::<GetBucketStart>(),
                |buffer| {
                    GetBucketStart::set(
                        buffer,
                        0,
                        bucket_id,
                        result_memory_id,
                        result_memory_offset,
                        data_memory_size,
                        data_memory_id,
                        data_memory_offset,
                    )
                },
            );
        }
    }

    /// `GetBucketData(...)`.
    pub fn get_bucket_data(
        &mut self,
        bucket_id: u32,
        offset: u32,
        size: u32,
        shared_memory_id: u32,
        shared_memory_offset: u32,
    ) {
        if let Some(at) = self.get_cmd_space::<GetBucketData>() {
            self.emit(
                at,
                entries_for::<GetBucketData>(0),
                fixed_entries::<GetBucketData>(),
                |buffer| {
                    GetBucketData::set(
                        buffer,
                        0,
                        bucket_id,
                        offset,
                        size,
                        shared_memory_id,
                        shared_memory_offset,
                    )
                },
            );
        }
    }

    /// `InsertFenceSync(sync_token_generator)`. The generator runs after the
    /// space is reserved, so a sync token is never made for a command that
    /// did not fit. Returns the release count, or 0 when there was no room.
    pub fn insert_fence_sync<F: FnOnce() -> u64>(&mut self, sync_token_generator: F) -> u64 {
        let Some(at) = self.get_cmd_space::<InsertFenceSync>() else {
            return 0;
        };
        // The release count is made after the space is taken: a flush inside
        // get_cmd_space may have released sync tokens already.
        let release_count = sync_token_generator();
        self.emit(
            at,
            entries_for::<InsertFenceSync>(0),
            fixed_entries::<InsertFenceSync>(),
            |buffer| InsertFenceSync::set(buffer, 0, release_count),
        );
        release_count
    }

    /// `HaveRingBuffer()` for the tests: the put offset, in entries.
    pub fn get_put_offset_for_test(&self) -> i32 {
        self.put
    }

    /// `OnMemoryDump(args, pmd)`. `digest` makes the GUID of a buffer that has
    /// no shared memory, and `tracing_process_id` is the process of the tracing
    /// library. Returns true.
    pub fn on_memory_dump(
        &self,
        args: MemoryDumpArgs,
        digest: &dyn Digest,
        tracing_process_id: u64,
        pmd: &mut dyn ProcessMemoryDump,
    ) -> bool {
        use crate::memory_dump::MemoryDumpLevelOfDetail;
        let Some(ring_buffer) = self.ring_buffer.as_ref() else {
            return true;
        };
        let dump = pmd.create_allocator_dump(&format!(
            "gpu/command_buffer_memory/buffer_0x{:x}",
            self.ring_buffer_id
        ));
        pmd.add_scalar(
            dump,
            NAME_SIZE,
            UNITS_BYTES,
            u64::from(self.ring_buffer_size),
        );

        if args.level_of_detail != MemoryDumpLevelOfDetail::Background {
            pmd.add_scalar(
                dump,
                "free_size",
                UNITS_BYTES,
                u64::from(self.get_total_free_entries_no_waiting().max(0) as u32)
                    * COMMAND_BUFFER_ENTRY_SIZE as u64,
            );
            let shared_memory_guid = ring_buffer.backing().get_guid();
            const IMPORTANCE: i32 = 2;
            if !shared_memory_guid.is_zero() {
                pmd.create_shared_memory_ownership_edge(dump, shared_memory_guid, IMPORTANCE);
            } else {
                let guid =
                    get_buffer_guid_for_tracing(digest, tracing_process_id, self.ring_buffer_id);
                pmd.create_shared_global_allocator_dump(guid);
                pmd.add_ownership_edge(dump, guid, IMPORTANCE);
            }
        }
        true
    }

    /// The start of `GetSpace`: it counts the command, and says when the time
    /// since the last flush should be checked.
    fn count_command_and_check(&mut self) -> bool {
        self.commands_issued = self.commands_issued.wrapping_add(1);
        self.flush_automatically && self.commands_issued % COMMANDS_PER_FLUSH_CHECK == 0
    }

    /// `PeriodicFlushCheck()`: flushes if the last flush was long ago.
    fn periodic_flush_check(&mut self) {
        let delay = Duration::from_micros(PERIODIC_FLUSH_DELAY_IN_MICROSECONDS);
        let overdue = match self.last_flush_time {
            Some(last) => last.elapsed() > delay,
            None => true,
        };
        if overdue {
            self.flush();
        }
    }

    /// `CalcImmediateEntries(waiting_count)`: how many entries can be written
    /// without waiting, and when to force a flush.
    fn calc_immediate_entries(&mut self, waiting_count: i32) {
        debug_assert!(waiting_count >= 0);
        // If not allocated, no entries are available. If not usable, it will not be
        // allocated.
        if !self.have_ring_buffer() {
            self.immediate_entry_count = 0;
            return;
        }

        // Get maximum safe contiguous entries.
        let curr_get = self.cached_get_offset;
        if curr_get > self.put {
            self.immediate_entry_count = curr_get - self.put - 1;
        } else {
            self.immediate_entry_count =
                self.total_entry_count - self.put - i32::from(curr_get == 0);
        }

        // Limit entry count to force early flushing.
        if self.flush_automatically {
            let mut limit = self.total_entry_count
                / if curr_get == self.last_flush_put {
                    AUTO_FLUSH_SMALL
                } else {
                    AUTO_FLUSH_BIG
                };
            let pending = (self.put + self.total_entry_count - self.last_ordering_barrier_put)
                .checked_rem(self.total_entry_count)
                .unwrap_or(0);
            if pending > 0 && pending >= limit {
                // Time to force flush.
                self.immediate_entry_count = 0;
            } else {
                // Limit the remaining entries, but not below waiting_count, which
                // prevents a deadlock when a command is bigger than the limit.
                limit -= pending;
                limit = if limit < waiting_count {
                    waiting_count
                } else {
                    limit
                };
                self.immediate_entry_count = if self.immediate_entry_count > limit {
                    limit
                } else {
                    self.immediate_entry_count
                };
            }
        }
    }

    /// `AllocateRingBuffer()`.
    fn allocate_ring_buffer(&mut self) -> bool {
        if !self.usable() {
            return false;
        }
        if self.have_ring_buffer() {
            return true;
        }
        let (buffer, id) = self.command_buffer.create_transfer_buffer(
            self.ring_buffer_size,
            0,
            TransferBufferAllocationOption::LoseContextOnOOM,
        );
        if id < 0 {
            self.usable = false;
            self.context_lost = true;
            self.calc_immediate_entries(0);
            return false;
        }
        self.set_get_buffer(id, buffer);
        true
    }

    /// `SetGetBuffer(id, buffer)`.
    fn set_get_buffer(&mut self, id: i32, buffer: Option<Rc<Buffer>>) {
        self.command_buffer.set_get_buffer(id);
        self.total_entry_count = 0;
        self.ring_buffer = buffer;
        self.ring_buffer_id = id;
        self.set_get_buffer_count = self.set_get_buffer_count.wrapping_add(1);
        if self.ring_buffer.is_some() {
            self.total_entry_count =
                (self.ring_buffer_size / COMMAND_BUFFER_ENTRY_SIZE as u32) as i32;
        }
        // The call to set_get_buffer above resets get and put to 0. There is no
        // need to ask the service for them.
        self.put = 0;
        self.last_flush_put = 0;
        self.last_ordering_barrier_put = 0;
        self.cached_get_offset = 0;
        self.service_on_old_buffer = true;
        self.calc_immediate_entries(0);
    }

    /// `WaitForGetOffsetInRange(start, end)`. Returns false on an error.
    fn wait_for_get_offset_in_range(&mut self, start: i32, end: i32) -> bool {
        debug_assert!(start >= 0 && start <= self.total_entry_count);
        debug_assert!(end >= 0 && end <= self.total_entry_count);
        let last_state =
            self.command_buffer
                .wait_for_get_offset_in_range(self.set_get_buffer_count, start, end);
        self.update_cached_state(&last_state);
        !self.context_lost
    }

    /// `GetTotalFreeEntriesNoWaiting()`.
    fn get_total_free_entries_no_waiting(&self) -> i32 {
        let current_get_offset = self.cached_get_offset;
        if current_get_offset > self.put {
            current_get_offset - self.put - 1
        } else {
            current_get_offset + self.total_entry_count
                - self.put
                - i32::from(current_get_offset == 0)
        }
    }

    /// `UpdateCachedState(state)`: takes the get offset, the token and the
    /// error from the command buffer state.
    fn update_cached_state(&mut self, state: &State) {
        // If the service has not seen the current get buffer yet, it is as if it
        // had processed nothing in it: get is 0.
        self.service_on_old_buffer = state.set_get_buffer_count != self.set_get_buffer_count;
        self.cached_get_offset = if self.service_on_old_buffer {
            0
        } else {
            state.get_offset
        };
        if !self.service_on_old_buffer
            && (self.cached_get_offset < 0 || self.cached_get_offset > self.total_entry_count)
        {
            self.command_buffer
                .force_lost_context(ContextLostReason::Guilty);
            self.free_ring_buffer();
            self.usable = false;
            self.context_lost = true;
            self.cached_get_offset = 0; // Safe fallback.
            return;
        }

        self.cached_last_token_read = state.token;
        // Don't go from a lost context to a working one.
        self.context_lost |= is_error(state.error);
    }

    /// Writes `words` at entry index `at` of the ring buffer.
    fn write_entries(&self, at: usize, words: &[CommandBufferEntry]) {
        let bytes: Vec<u8> = words
            .iter()
            .flat_map(|word| word.value_uint32().to_le_bytes())
            .collect();
        self.write_bytes(at * COMMAND_BUFFER_ENTRY_SIZE, &bytes);
    }

    /// Writes `data` at byte offset `at` of the ring buffer.
    fn write_bytes(&self, at: usize, data: &[u8]) {
        if let (Some(ring_buffer), Ok(offset)) = (self.ring_buffer.as_ref(), u32::try_from(at)) {
            ring_buffer.write_bytes(offset, data);
        }
    }

    /// Builds a command in a scratch buffer with `fill`, and writes its fixed
    /// part at `at`. The immediate data is not part of `fixed`.
    fn emit(
        &mut self,
        at: usize,
        scratch_len: usize,
        fixed: usize,
        fill: impl FnOnce(&mut [CommandBufferEntry]) -> Option<usize>,
    ) {
        let mut scratch = vec![CommandBufferEntry::default(); scratch_len];
        let filled = fill(&mut scratch);
        debug_assert!(filled.is_some(), "the command does not fit its space");
        if filled.is_some() && fixed <= scratch.len() {
            self.write_entries(at, &scratch[..fixed]);
        }
    }
}

impl Drop for CommandBufferHelper {
    /// `~CommandBufferHelper()`.
    fn drop(&mut self) {
        self.free_ring_buffer();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpu_command_buffer_s1::buffer::make_memory_buffer;
    use gpu_command_buffer_s1::command_buffer::State as CbState;
    use std::cell::RefCell;

    /// A command buffer that keeps its state in a shared cell, so that the
    /// test can read it while the helper owns the command buffer.
    #[derive(Default)]
    struct Shared {
        flushes: u32,
        put: i32,
        token: i32,
        get: i32,
        set_get_buffer_count: u32,
        lost: bool,
        buffers: Vec<Rc<Buffer>>,
        next_id: i32,
    }

    struct Fake(Rc<RefCell<Shared>>);

    impl CommandBuffer for Fake {
        fn get_last_state(&mut self) -> CbState {
            self.state()
        }
        fn flush(&mut self, put_offset: i32) {
            let mut s = self.0.borrow_mut();
            s.flushes += 1;
            s.put = put_offset;
            s.get = put_offset;
        }
        fn ordering_barrier(&mut self, put_offset: i32) {
            self.flush(put_offset);
        }
        fn wait_for_token_in_range(&mut self, _start: i32, _end: i32) -> CbState {
            self.state()
        }
        fn wait_for_get_offset_in_range(
            &mut self,
            _set_get_buffer_count: u32,
            _start: i32,
            _end: i32,
        ) -> CbState {
            self.state()
        }
        fn set_get_buffer(&mut self, _id: i32) {
            let mut s = self.0.borrow_mut();
            s.set_get_buffer_count += 1;
            s.get = 0;
            s.put = 0;
        }
        fn create_transfer_buffer(
            &mut self,
            size: u32,
            alignment: u32,
            _option: TransferBufferAllocationOption,
        ) -> (Option<Rc<Buffer>>, i32) {
            let mut s = self.0.borrow_mut();
            s.next_id += 1;
            let buffer = make_memory_buffer(size, alignment);
            s.buffers.push(buffer.clone());
            (Some(buffer), s.next_id)
        }
        fn destroy_transfer_buffer(&mut self, _id: i32) {}
        fn force_lost_context(&mut self, _reason: ContextLostReason) {
            self.0.borrow_mut().lost = true;
        }
    }

    impl Fake {
        fn state(&self) -> CbState {
            let s = self.0.borrow();
            CbState {
                get_offset: s.get,
                token: s.token,
                set_get_buffer_count: s.set_get_buffer_count,
                ..CbState::default()
            }
        }
    }

    fn helper_with(size: u32) -> (CommandBufferHelper, Rc<RefCell<Shared>>) {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let mut helper = CommandBufferHelper::new(Box::new(Fake(shared.clone())));
        assert_eq!(helper.initialize(size), ContextResult::Success);
        (helper, shared)
    }

    #[test]
    fn initialize_allocates_the_ring_buffer() {
        let (helper, shared) = helper_with(1024);
        assert!(helper.have_ring_buffer());
        assert!(helper.usable());
        assert_eq!(helper.get_ring_buffer_id(), 1);
        assert_eq!(shared.borrow().buffers.len(), 1);
        assert_eq!(helper.get_put_offset_for_test(), 0);
    }

    #[test]
    fn insert_token_counts_up_and_writes_set_token() {
        let (mut helper, _shared) = helper_with(1024);
        assert_eq!(helper.insert_token(), 1);
        assert_eq!(helper.insert_token(), 2);
        assert_eq!(helper.get_put_offset_for_test(), 4);
        let buffer = helper.get_ring_buffer().expect("ring buffer");
        let words = buffer.read_bytes(0, 16).expect("bytes");
        // Header: command 1 (SetToken) with size 2, then the token.
        assert_eq!(&words[0..4], &((1u32 << 21) | 2).to_le_bytes());
        assert_eq!(&words[4..8], &1u32.to_le_bytes());
        assert_eq!(&words[8..12], &((1u32 << 21) | 2).to_le_bytes());
        assert_eq!(&words[12..16], &2u32.to_le_bytes());
    }

    #[test]
    fn noop_takes_the_given_entries() {
        let (mut helper, _shared) = helper_with(1024);
        helper.noop(3);
        assert_eq!(helper.get_put_offset_for_test(), 3);
    }

    #[test]
    fn flush_wraps_put_and_counts_generations() {
        let (mut helper, shared) = helper_with(64);
        helper.flush();
        let generation = helper.flush_generation();
        assert!(generation >= 1);
        assert!(shared.borrow().flushes >= 1);
        helper.flush_lazy();
        assert_eq!(helper.flush_generation(), generation);
    }

    #[test]
    fn set_bucket_data_immediate_copies_data_after_header() {
        let (mut helper, _shared) = helper_with(1024);
        helper.set_bucket_data_immediate(7, 0, &[1, 2, 3, 4, 5], 5);
        // Header (1 entry), 3 fields (3 entries), then 5 bytes: 2 entries.
        assert_eq!(helper.get_put_offset_for_test(), 6);
        let buffer = helper.get_ring_buffer().expect("ring buffer");
        assert_eq!(buffer.read_bytes(16, 5), Some(vec![1, 2, 3, 4, 5]));
    }
}
