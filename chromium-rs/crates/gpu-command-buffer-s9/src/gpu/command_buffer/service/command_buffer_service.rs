// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/command_buffer_service.h` and `.cc`.
//!
//! The service owns the state of one command buffer on the GPU side: the get
//! and put offsets, the ring buffer, the token and the error. It runs the
//! commands with an [`AsyncAPIInterface`] handler.
//!
//! Differences from the C++ code:
//!
//! - `TransferBufferManager` is in no crate. The service takes it as the trait
//!   [`TransferBufferManager`], which the caller supplies to the constructor.
//!   The C++ constructor makes the manager from the memory tracker.
//! - `CommandBufferSharedState` (`command_buffer_shared.h`) is in no crate.
//!   Its `Write` is the method [`SharedStateBuffer::write`], and the memory is
//!   the caller's.
//! - The client is owned by the service (`Box`). C++ keeps a raw pointer.
//! - The parse slice size is a parameter, [`CommandBufferService::with_slice_size`].
//!   The C++ code reads the feature `kIncreasedCmdBufferParseSlice` once, and
//!   that feature is only partly ported in `gpu-config-s1`.
//! - The ring buffer is an `Rc<Buffer>`, and the commands are passed to the
//!   handler as a copy of their bytes.
//! - `AppleGpuMemoryDumpProvider` is compiled for macOS only, so it is not
//!   ported.

use std::cell::Cell;
use std::rc::Rc;

use gpu_command_buffer_s1::buffer::{get_next_buffer_id, make_memory_buffer, Buffer};
use gpu_command_buffer_s1::command_buffer::State;
use gpu_command_buffer_s1::constants::error::{is_error, ContextLostReason, Error};
use gpu_command_buffer_s3::async_api_interface::AsyncAPIInterface;

/// `CommandBufferService::kParseCommandsSliceSmall`.
pub const PARSE_COMMANDS_SLICE_SMALL: i32 = 20;

/// `CommandBufferService::kParseCommandsSliceLarge`.
pub const PARSE_COMMANDS_SLICE_LARGE: i32 = 100;

/// The size of a command buffer entry, in bytes.
const ENTRY_SIZE: u32 = 4;

/// `CommandBufferServiceClient::CommandBatchProcessedResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandBatchProcessedResult {
    ContinueExecution,
    PauseExecution,
}

/// `CommandBufferServiceClient`.
pub trait CommandBufferServiceClient {
    /// `OnCommandBatchProcessed()`.
    fn on_command_batch_processed(&mut self) -> CommandBatchProcessedResult;

    /// `OnParseError()`.
    fn on_parse_error(&mut self);
}

/// `TransferBufferManager`, which is in no crate. These are the calls that the
/// service makes.
pub trait TransferBufferManager {
    /// `DestroyTransferBuffer(id)`.
    fn destroy_transfer_buffer(&mut self, id: i32);

    /// `GetTransferBuffer(id)`: `None` for an unknown ID.
    fn get_transfer_buffer(&mut self, id: i32) -> Option<Rc<Buffer>>;

    /// `RegisterTransferBuffer(id, buffer)`: false when the ID is in use.
    fn register_transfer_buffer(&mut self, id: i32, buffer: Rc<Buffer>) -> bool;

    /// `shared_memory_bytes_allocated()`.
    fn shared_memory_bytes_allocated(&self) -> usize;
}

/// The memory of `CommandBufferSharedState`, which the service writes its
/// state to.
pub trait SharedStateBuffer {
    /// `GetSize()` of the buffer.
    fn size(&self) -> usize;

    /// `sizeof(CommandBufferSharedState)`.
    fn required_size(&self) -> usize;

    /// `CommandBufferSharedState::Write(state)`.
    fn write(&mut self, state: &State);
}

/// `CommandBufferServiceBase`: the interface of the service that the decoder
/// uses.
pub trait CommandBufferServiceBase {
    /// `GetState()`.
    fn get_state(&mut self) -> State;

    /// `SetReleaseCount(release_count)`.
    fn set_release_count(&mut self, release_count: u64);

    /// `GetTransferBuffer(id)`.
    fn get_transfer_buffer(&mut self, id: i32) -> Option<Rc<Buffer>>;

    /// `SetToken(token)`.
    fn set_token(&mut self, token: i32);

    /// `SetParseError(error)`. Only the first error is kept, and the client is
    /// told about it.
    fn set_parse_error(&mut self, error: Error);

    /// `SetContextLostReason(reason)`.
    fn set_context_lost_reason(&mut self, reason: ContextLostReason);
}

/// `GetCommandBufferSliceSize()` with its feature decided by the caller: the
/// large slice when the feature is on, the small one otherwise.
pub fn command_buffer_slice_size(increased_parse_slice: bool) -> i32 {
    if increased_parse_slice {
        PARSE_COMMANDS_SLICE_LARGE
    } else {
        PARSE_COMMANDS_SLICE_SMALL
    }
}

/// `CommandBufferService`.
pub struct CommandBufferService {
    client: Box<dyn CommandBufferServiceClient>,
    transfer_buffer_manager: Box<dyn TransferBufferManager>,
    state: State,
    put_offset: i32,
    num_entries: i32,
    ring_buffer: Option<Rc<Buffer>>,
    shared_state_buffer: Option<Box<dyn SharedStateBuffer>>,
    slice_size: i32,
    /// `scheduled_`. It is shared with the handler through
    /// [`CommandBufferService::scheduled_handle`], so that a handler that runs
    /// inside `flush` can unschedule the service, as the C++ handler does.
    scheduled: Rc<Cell<bool>>,
    paused: bool,
}

impl CommandBufferService {
    /// `CommandBufferService(client, memory_tracker)`, with the transfer buffer
    /// manager given by the caller and the small parse slice.
    pub fn new(
        client: Box<dyn CommandBufferServiceClient>,
        transfer_buffer_manager: Box<dyn TransferBufferManager>,
    ) -> Self {
        Self::with_slice_size(client, transfer_buffer_manager, PARSE_COMMANDS_SLICE_SMALL)
    }

    /// The same, with the number of commands that one handler call runs.
    pub fn with_slice_size(
        client: Box<dyn CommandBufferServiceClient>,
        transfer_buffer_manager: Box<dyn TransferBufferManager>,
        slice_size: i32,
    ) -> Self {
        // DCHECK(client_) holds, since the client is a box.
        Self {
            client,
            transfer_buffer_manager,
            state: State {
                token: 0,
                ..State::default()
            },
            put_offset: 0,
            num_entries: 0,
            ring_buffer: None,
            shared_state_buffer: None,
            slice_size,
            scheduled: Rc::new(Cell::new(true)),
            paused: false,
        }
    }

    /// `UpdateState()`: the generation goes up, and the state is written to the
    /// shared state, when there is some.
    pub fn update_state(&mut self) {
        self.state.generation = self.state.generation.wrapping_add(1);
        if let Some(shared) = self.shared_state_buffer.as_mut() {
            shared.write(&self.state);
        }
    }

    /// `Flush(put_offset, handler)`: runs the commands from the get offset up
    /// to `put_offset`, in slices, until they are all done, an error happens,
    /// or the client pauses the execution.
    ///
    /// A put offset outside the ring buffer is a parse error.
    pub fn flush(&mut self, put_offset: i32, handler: &mut dyn AsyncAPIInterface) {
        if put_offset < 0 || put_offset >= self.num_entries {
            self.set_parse_error(Error::OutOfBounds);
            return;
        }
        self.put_offset = put_offset;
        debug_assert!(self.ring_buffer.is_some());
        if self.state.error != Error::NoError {
            return;
        }
        debug_assert!(self.scheduled());
        if self.paused {
            self.paused = false;
        }

        handler.begin_decoding();
        if self.state.error != Error::NoError {
            handler.end_decoding();
            return;
        }

        let mut end = if self.put_offset < self.state.get_offset {
            self.num_entries
        } else {
            self.put_offset
        };
        while self.put_offset != self.state.get_offset {
            let num_entries = end - self.state.get_offset;
            let mut entries_processed = 0;
            let Some(bytes) = self.entries_from_get(num_entries) else {
                self.set_parse_error(Error::OutOfBounds);
                break;
            };
            let error = handler.do_commands(
                self.slice_size as u32,
                &bytes,
                num_entries,
                Some(&mut entries_processed),
            );
            self.state.get_offset += entries_processed;
            debug_assert!(self.state.get_offset <= self.num_entries);
            if self.state.get_offset == self.num_entries {
                end = self.put_offset;
                self.state.get_offset = 0;
            }
            if is_error(error) {
                self.set_parse_error(error);
                break;
            }
            if self.client.on_command_batch_processed()
                == CommandBatchProcessedResult::PauseExecution
            {
                self.paused = true;
                break;
            }
            if !self.scheduled() {
                break;
            }
        }
        handler.end_decoding();
    }

    /// The bytes of `count` entries from the get offset of the ring buffer.
    /// `None` when they are not in the buffer.
    fn entries_from_get(&self, count: i32) -> Option<Vec<u8>> {
        let ring = self.ring_buffer.as_ref()?;
        let offset = u32::try_from(self.state.get_offset)
            .ok()?
            .checked_mul(ENTRY_SIZE)?;
        let len = u32::try_from(count).ok()?.checked_mul(ENTRY_SIZE)?;
        ring.read_bytes(offset, len)
    }

    /// `SetGetBuffer(transfer_buffer_id)`: the ring buffer is the transfer
    /// buffer with this ID. An unknown ID leaves no ring buffer. The get and
    /// put offsets go back to 0.
    ///
    /// # Panics
    ///
    /// Debug builds panic when the offsets are not equal and there is no error
    /// (the DCHECK), and when the size is not a whole number of entries.
    pub fn set_get_buffer(&mut self, transfer_buffer_id: i32) {
        debug_assert!(
            self.put_offset == self.state.get_offset || self.state.error != Error::NoError
        );
        self.put_offset = 0;
        self.state.get_offset = 0;
        self.state.set_get_buffer_count = self.state.set_get_buffer_count.wrapping_add(1);

        let transfer_buffer = self.get_transfer_buffer(transfer_buffer_id);
        match &transfer_buffer {
            Some(buffer) => {
                let size = buffer.size();
                debug_assert_eq!(size % ENTRY_SIZE, 0);
                self.num_entries = (size / ENTRY_SIZE) as i32;
            }
            None => self.num_entries = 0,
        }
        self.ring_buffer = transfer_buffer;
        self.update_state();
    }

    /// `SetSharedStateBuffer(shared_state_buffer)`: the state is written to this
    /// memory from now on.
    ///
    /// # Panics
    ///
    /// Debug builds panic when the buffer is smaller than the shared state.
    pub fn set_shared_state_buffer(&mut self, shared_state_buffer: Box<dyn SharedStateBuffer>) {
        debug_assert!(shared_state_buffer.size() >= shared_state_buffer.required_size());
        self.shared_state_buffer = Some(shared_state_buffer);
        self.update_state();
    }

    /// `CreateTransferBuffer(size, id, alignment)`: makes a transfer buffer with
    /// a new ID. Returns the buffer and the ID. When the buffer cannot be made,
    /// the ID is -1 and the buffer is `None`.
    pub fn create_transfer_buffer(
        &mut self,
        size: u32,
        alignment: u32,
    ) -> (Option<Rc<Buffer>>, i32) {
        let id = get_next_buffer_id();
        let result = self.create_transfer_buffer_with_id(size, id, alignment);
        if result.is_none() {
            return (None, -1);
        }
        (result, id)
    }

    /// `CreateTransferBufferWithId(size, id, alignment)`. A failed registration
    /// is an out-of-bounds parse error, and the result is `None`.
    pub fn create_transfer_buffer_with_id(
        &mut self,
        size: u32,
        id: i32,
        alignment: u32,
    ) -> Option<Rc<Buffer>> {
        let buffer = make_memory_buffer(size, alignment);
        if !self.register_transfer_buffer(id, buffer.clone()) {
            self.set_parse_error(Error::OutOfBounds);
            return None;
        }
        Some(buffer)
    }

    /// `RegisterTransferBuffer(id, buffer)`.
    pub fn register_transfer_buffer(&mut self, id: i32, buffer: Rc<Buffer>) -> bool {
        self.transfer_buffer_manager
            .register_transfer_buffer(id, buffer)
    }

    /// `DestroyTransferBuffer(id)`.
    pub fn destroy_transfer_buffer(&mut self, id: i32) {
        self.transfer_buffer_manager.destroy_transfer_buffer(id);
    }

    /// `SetScheduled(scheduled)`.
    pub fn set_scheduled(&self, scheduled: bool) {
        self.scheduled.set(scheduled);
    }

    /// `scheduled()`.
    pub fn scheduled(&self) -> bool {
        self.scheduled.get()
    }

    /// A shared handle to the scheduled flag. The C++ handler of `Flush` holds
    /// the service and calls `SetScheduled` from `DoCommands`. Here `flush`
    /// borrows the service while the handler runs, so the handler holds this
    /// handle instead and sets the flag through it.
    pub fn scheduled_handle(&self) -> Rc<Cell<bool>> {
        self.scheduled.clone()
    }

    /// `put_offset()`.
    pub fn put_offset(&self) -> i32 {
        self.put_offset
    }

    /// `SetGetOffsetForTest(get_offset)`.
    pub fn set_get_offset_for_test(&mut self, get_offset: i32) {
        self.state.get_offset = get_offset;
    }

    /// `GetSharedMemoryBytesAllocated()`.
    pub fn get_shared_memory_bytes_allocated(&self) -> usize {
        self.transfer_buffer_manager.shared_memory_bytes_allocated()
    }
}

impl CommandBufferServiceBase for CommandBufferService {
    fn get_state(&mut self) -> State {
        self.state.clone()
    }

    fn set_release_count(&mut self, release_count: u64) {
        // C++ logs an error when the count goes back. The log is not written.
        self.state.release_count = release_count;
        self.update_state();
    }

    fn get_transfer_buffer(&mut self, id: i32) -> Option<Rc<Buffer>> {
        self.transfer_buffer_manager.get_transfer_buffer(id)
    }

    fn set_token(&mut self, token: i32) {
        self.state.token = token;
        self.update_state();
    }

    fn set_parse_error(&mut self, error: Error) {
        if self.state.error == Error::NoError {
            self.state.error = error;
            self.client.on_parse_error();
        }
    }

    fn set_context_lost_reason(&mut self, reason: ContextLostReason) {
        self.state.context_lost_reason = reason;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::{HashMap, VecDeque};

    use gpu_command_buffer_s1::constants::error::Error;

    /// A transfer buffer manager for the tests. It keeps the buffers by ID.
    #[derive(Default)]
    struct FakeTransferBufferManager {
        buffers: HashMap<i32, Rc<Buffer>>,
    }

    impl TransferBufferManager for FakeTransferBufferManager {
        fn destroy_transfer_buffer(&mut self, id: i32) {
            self.buffers.remove(&id);
        }

        fn get_transfer_buffer(&mut self, id: i32) -> Option<Rc<Buffer>> {
            self.buffers.get(&id).cloned()
        }

        fn register_transfer_buffer(&mut self, id: i32, buffer: Rc<Buffer>) -> bool {
            if self.buffers.contains_key(&id) {
                return false;
            }
            self.buffers.insert(id, buffer);
            true
        }

        fn shared_memory_bytes_allocated(&self) -> usize {
            self.buffers.values().map(|b| b.size() as usize).sum()
        }
    }

    /// The client of the tests. It counts the batches and the parse errors.
    /// A pausing client pauses from the second batch on, as
    /// `CommandBufferServicePauseExecutionTest` does. The others continue.
    struct FakeClient {
        pauses: bool,
        batch_calls: Rc<Cell<u32>>,
        parse_errors: Rc<Cell<u32>>,
        pause: Rc<Cell<bool>>,
    }

    impl CommandBufferServiceClient for FakeClient {
        fn on_command_batch_processed(&mut self) -> CommandBatchProcessedResult {
            self.batch_calls.set(self.batch_calls.get() + 1);
            if self.pauses && self.batch_calls.get() == 2 {
                self.pause.set(true);
            }
            if self.pauses && self.pause.get() {
                CommandBatchProcessedResult::PauseExecution
            } else {
                CommandBatchProcessedResult::ContinueExecution
            }
        }

        fn on_parse_error(&mut self) {
            self.parse_errors.set(self.parse_errors.get() + 1);
        }
    }

    /// The handler of the tests, which is `AsyncAPIMock`: each call of
    /// `do_commands` must match the next expectation, which gives the number
    /// of entries, the error and the number of entries processed.
    #[derive(Default)]
    struct ScriptedHandler {
        script: VecDeque<(i32, Error, i32)>,
    }

    impl AsyncAPIInterface for ScriptedHandler {
        fn begin_decoding(&mut self) {}

        fn end_decoding(&mut self) {}

        fn do_commands(
            &mut self,
            _num_commands: u32,
            buffer: &[u8],
            num_entries: i32,
            entries_processed: Option<&mut i32>,
        ) -> Error {
            let (expected, error, processed) = self
                .script
                .pop_front()
                .expect("DoCommands was called without an expectation");
            assert_eq!(num_entries, expected);
            assert_eq!(buffer.len(), num_entries as usize * 4);
            if let Some(entries_processed) = entries_processed {
                *entries_processed = processed;
            }
            error
        }

        fn get_log_prefix(&self) -> &str {
            "test"
        }
    }

    /// The fixture of `CommandBufferServiceTest`.
    struct Fixture {
        service: CommandBufferService,
        handler: ScriptedHandler,
        batch_calls: Rc<Cell<u32>>,
        parse_errors: Rc<Cell<u32>>,
        pause: Rc<Cell<bool>>,
        buffer: Option<Rc<Buffer>>,
    }

    /// `header` of a command: the size in the low 21 bits, then the command.
    fn header(size: u32, command: u32) -> u32 {
        (command << 21) | size
    }

    impl Fixture {
        /// `MakeService(entry_count)`: a new service, with a ring buffer of
        /// `entry_count` entries.
        fn new(entry_count: u32) -> Self {
            Self::with_client(entry_count, false)
        }

        /// The same, with the client that pauses.
        fn new_pausing(entry_count: u32) -> Self {
            Self::with_client(entry_count, true)
        }

        fn with_client(entry_count: u32, pauses: bool) -> Self {
            let batch_calls = Rc::new(Cell::new(0));
            let parse_errors = Rc::new(Cell::new(0));
            let pause = Rc::new(Cell::new(false));
            let client = FakeClient {
                pauses,
                batch_calls: batch_calls.clone(),
                parse_errors: parse_errors.clone(),
                pause: pause.clone(),
            };
            let mut fx = Self {
                service: CommandBufferService::new(
                    Box::new(client),
                    Box::new(FakeTransferBufferManager::default()),
                ),
                handler: ScriptedHandler::default(),
                batch_calls,
                parse_errors,
                pause,
                buffer: None,
            };
            fx.set_new_get_buffer(entry_count * ENTRY_SIZE);
            fx
        }

        fn put(&self) -> i32 {
            self.service.put_offset()
        }

        fn get(&mut self) -> i32 {
            self.service.get_state().get_offset
        }

        /// `AddDoCommandsExpect`.
        fn add_expect(&mut self, error: Error, num_entries: i32, num_processed: i32) {
            self.handler
                .script
                .push_back((num_entries, error, num_processed));
        }

        /// `SetPutAndProcessAllCommands(put)`: flushes, and checks that the put
        /// offset is the one that was given. Returns the error of the state.
        fn process_all(&mut self, put: i32) -> Error {
            self.service.flush(put, &mut self.handler);
            assert_eq!(put, self.put());
            self.service.get_state().error
        }

        /// The entry at index `at` is the 32-bit word `word`.
        fn write_entry(&self, at: i32, word: u32) {
            let buffer = self.buffer.as_ref().expect("a ring buffer is set");
            let offset = at as u32 * ENTRY_SIZE;
            assert!(buffer.write_bytes(offset, &word.to_le_bytes()));
        }

        /// `SetNewGetBuffer(size)`: a new transfer buffer, which is the ring
        /// buffer. Returns its ID.
        fn set_new_get_buffer(&mut self, size: u32) -> i32 {
            let (buffer, id) = self.service.create_transfer_buffer(size, 0);
            self.buffer = buffer;
            self.service.set_get_buffer(id);
            id
        }

        /// `AdvancePut(entries)`: writes one command of `entries` entries at the
        /// put offset, and processes it.
        fn advance_put(&mut self, entries: i32) {
            let mut put = self.put();
            self.write_entry(put, header(entries as u32, 1));
            put += entries;
            self.add_expect(Error::NoError, entries, entries);
            assert_eq!(Error::NoError, self.process_all(put));
            assert_eq!(put, self.put());
            self.verify();
        }

        /// `Mock::VerifyAndClearExpectations`: every expected call was made.
        fn verify(&self) {
            assert!(
                self.handler.script.is_empty(),
                "expected calls were not made"
            );
        }
    }

    const ENTRY_SIZE: u32 = 4;

    #[test]
    fn test_init() {
        let mut fx = Fixture::new(10);
        let state = fx.service.get_state();
        assert_eq!(0, fx.get());
        assert_eq!(0, fx.put());
        assert_eq!(0, state.token);
        assert_eq!(Error::NoError, state.error);
    }

    #[test]
    fn test_empty() {
        let mut fx = Fixture::new(10);
        // No DoCommands call is expected.
        assert_eq!(Error::NoError, fx.process_all(0));
        assert_eq!(0, fx.get());
    }

    #[test]
    fn test_simple() {
        let mut fx = Fixture::new(10);
        let mut put = fx.put();
        fx.write_entry(put, header(1, 123));
        put += 1;
        fx.add_expect(Error::NoError, 1, 1);
        assert_eq!(Error::NoError, fx.process_all(put));
        assert_eq!(put, fx.get());
        fx.verify();

        fx.write_entry(put, header(3, 456));
        put += 1;
        fx.write_entry(put, 2134);
        put += 1;
        fx.write_entry(put, 1.0f32.to_bits());
        put += 1;
        fx.add_expect(Error::NoError, 3, 3);
        assert_eq!(Error::NoError, fx.process_all(put));
        assert_eq!(put, fx.get());
        fx.verify();
    }

    #[test]
    fn test_multiple_commands() {
        let mut fx = Fixture::new(10);
        let mut put = fx.put();
        fx.write_entry(put, header(2, 789));
        fx.write_entry(put + 1, 5151);
        fx.write_entry(put + 2, header(2, 876));
        fx.write_entry(put + 3, 3434);
        put += 4;
        fx.add_expect(Error::NoError, 4, 4);
        assert_eq!(Error::NoError, fx.process_all(put));
        assert_eq!(put, fx.get());
        fx.verify();

        fx.write_entry(put, header(2, 123));
        fx.write_entry(put + 1, 5656);
        fx.write_entry(put + 2, header(2, 321));
        fx.write_entry(put + 3, 7878);
        put += 4;
        fx.add_expect(Error::NoError, 4, 4);
        assert_eq!(Error::NoError, fx.process_all(put));
        assert_eq!(put, fx.get());
        fx.verify();
    }

    #[test]
    fn test_wrap() {
        let mut fx = Fixture::new(5);
        let mut put = fx.put();
        for i in 0..3 {
            fx.write_entry(put, header(1, i));
            put += 1;
        }
        fx.add_expect(Error::NoError, 3, 3);
        assert_eq!(Error::NoError, fx.process_all(put));
        assert_eq!(put, fx.get());
        fx.verify();

        fx.write_entry(put, header(2, 3));
        put += 1;
        fx.write_entry(put, 5);
        put += 1;
        assert_eq!(5, put);
        // The commands wrap around to the start of the buffer.
        put = 0;
        fx.write_entry(put, header(2, 4));
        fx.write_entry(put + 1, 6);
        put += 2;
        fx.add_expect(Error::NoError, 2, 2);
        fx.add_expect(Error::NoError, 2, 2);
        assert_eq!(Error::NoError, fx.process_all(put));
        assert_eq!(put, fx.get());
        fx.verify();
    }

    #[test]
    fn test_error() {
        let mut fx = Fixture::new(5);
        let mut put = fx.put();
        fx.write_entry(put, header(0, 3));
        put += 1;
        fx.add_expect(Error::InvalidSize, 1, 0);
        assert_eq!(Error::InvalidSize, fx.process_all(put));
        assert_eq!(1, fx.parse_errors.get());
        fx.verify();

        let mut fx = Fixture::new(5);
        let mut put = fx.put();
        fx.write_entry(put, header(6, 3));
        put += 1;
        fx.add_expect(Error::OutOfBounds, 1, 0);
        assert_eq!(Error::OutOfBounds, fx.process_all(put));
        assert_eq!(1, fx.parse_errors.get());
        fx.verify();

        // After an error, the next flush does not run the commands again.
        let mut fx = Fixture::new(5);
        let mut put = fx.put();
        fx.write_entry(put, header(1, 3));
        put += 1;
        let put_post_fail = put;
        fx.write_entry(put, header(1, 4));
        put += 1;
        fx.add_expect(Error::UnknownCommand, 2, 1);
        assert_eq!(Error::UnknownCommand, fx.process_all(put));
        assert_eq!(1, fx.parse_errors.get());
        assert_eq!(put_post_fail, fx.get());
        assert_eq!(Error::UnknownCommand, fx.process_all(put));
        assert_eq!(1, fx.parse_errors.get());
        assert_eq!(put_post_fail, fx.get());
        fx.verify();

        // A put offset past the end is an out-of-bounds error.
        let num_entries: u32 = 5;
        let mut fx = Fixture::new(num_entries);
        fx.advance_put(2);
        assert_eq!(2, fx.put());
        fx.service.flush(num_entries as i32 + 1, &mut fx.handler);
        let state = fx.service.get_state();
        assert_eq!(2, fx.put());
        assert_eq!(Error::OutOfBounds, state.error);
        assert_eq!(1, fx.parse_errors.get());

        // A negative put offset is an out-of-bounds error.
        let mut fx = Fixture::new(num_entries);
        fx.advance_put(2);
        assert_eq!(2, fx.put());
        fx.service.flush(-1, &mut fx.handler);
        let state = fx.service.get_state();
        assert_eq!(2, fx.put());
        assert_eq!(Error::OutOfBounds, state.error);
        assert_eq!(1, fx.parse_errors.get());
    }

    #[test]
    fn set_buffer() {
        let mut fx = Fixture::new(5);
        fx.advance_put(2);
        assert_eq!(2, fx.get());
        let state1 = fx.service.get_state();
        let id = fx.set_new_get_buffer(5 * ENTRY_SIZE);
        let state2 = fx.service.get_state();
        assert_eq!(0, fx.get());
        assert_eq!(0, fx.put());
        assert_eq!(Error::NoError, state2.error);
        assert_eq!(state1.token, state2.token);
        assert_eq!(state1.set_get_buffer_count + 1, state2.set_get_buffer_count);

        fx.advance_put(2);
        assert_eq!(2, fx.get());
        fx.service.destroy_transfer_buffer(id);
        let state3 = fx.service.get_state();
        assert_eq!(2, fx.get());
        assert_eq!(2, fx.put());
        assert_eq!(Error::NoError, state3.error);
        assert_eq!(state2.set_get_buffer_count, state3.set_get_buffer_count);

        fx.advance_put(2);
        assert_eq!(4, fx.get());
        fx.service.set_get_buffer(-1);
        let state4 = fx.service.get_state();
        assert_eq!(0, fx.get());
        assert_eq!(0, fx.put());
        assert_eq!(Error::NoError, state4.error);
        assert_eq!(state3.set_get_buffer_count + 1, state4.set_get_buffer_count);

        // With no ring buffer, a put offset is out of bounds.
        fx.service.flush(2, &mut fx.handler);
        let state5 = fx.service.get_state();
        assert_eq!(0, fx.put());
        assert_eq!(Error::OutOfBounds, state5.error);
        assert_eq!(1, fx.parse_errors.get());
    }

    #[test]
    fn invalid_set_buffer() {
        let mut fx = Fixture::new(3);
        let state1 = fx.service.get_state();
        fx.service.set_get_buffer(-1);
        let state2 = fx.service.get_state();
        assert_eq!(0, fx.get());
        assert_eq!(0, fx.put());
        assert_eq!(Error::NoError, state2.error);
        assert_eq!(state1.token, state2.token);
        assert_eq!(state1.set_get_buffer_count + 1, state2.set_get_buffer_count);

        fx.service.flush(2, &mut fx.handler);
        let state3 = fx.service.get_state();
        assert_eq!(0, fx.put());
        assert_eq!(Error::OutOfBounds, state3.error);
        assert_eq!(1, fx.parse_errors.get());
    }

    #[test]
    fn token() {
        let mut fx = Fixture::new(3);
        fx.service.set_token(7);
        assert_eq!(7, fx.service.get_state().token);
    }

    #[test]
    fn can_set_parse_error() {
        let mut fx = Fixture::new(3);
        fx.service.set_parse_error(Error::InvalidSize);
        assert_eq!(1, fx.parse_errors.get());
        assert_eq!(Error::InvalidSize, fx.service.get_state().error);
        // Only the first error is kept, and the client is not told again.
        fx.service.set_parse_error(Error::OutOfBounds);
        assert_eq!(1, fx.parse_errors.get());
        assert_eq!(Error::InvalidSize, fx.service.get_state().error);
    }

    #[test]
    fn pause_execution_commands_processed() {
        let mut fx = Fixture::new_pausing(3);
        fx.add_expect(Error::NoError, 2, 1);
        fx.add_expect(Error::NoError, 1, 1);
        assert_eq!(Error::NoError, fx.process_all(2));
        assert_eq!(2, fx.batch_calls.get());
        fx.verify();
    }

    #[test]
    fn pause_execution_pause() {
        let mut fx = Fixture::new_pausing(5);
        fx.add_expect(Error::NoError, 4, 1);
        fx.add_expect(Error::NoError, 3, 1);
        assert_eq!(Error::NoError, fx.process_all(4));
        assert_eq!(2, fx.get());
        assert_eq!(4, fx.put());
        assert_eq!(2, fx.batch_calls.get());
        assert!(fx.pause.get());
        fx.verify();

        fx.pause.set(false);
        fx.add_expect(Error::NoError, 2, 1);
        fx.add_expect(Error::NoError, 1, 1);
        assert_eq!(Error::NoError, fx.process_all(4));
        assert_eq!(4, fx.get());
        assert_eq!(4, fx.put());
        assert_eq!(4, fx.batch_calls.get());
        assert!(!fx.pause.get());
        fx.verify();
    }

    /// `CommandBufferServiceUnscheduleExecutionTest`: the handler unschedules
    /// the service on its second call, and defers that command. It holds the
    /// scheduled flag, because `flush` borrows the service while it runs.
    struct UnscheduleHandler {
        scheduled: Rc<Cell<bool>>,
        calls: u32,
    }

    impl AsyncAPIInterface for UnscheduleHandler {
        fn begin_decoding(&mut self) {}

        fn end_decoding(&mut self) {}

        fn do_commands(
            &mut self,
            _num_commands: u32,
            _buffer: &[u8],
            _num_entries: i32,
            entries_processed: Option<&mut i32>,
        ) -> Error {
            self.calls += 1;
            let (processed, error) = if self.calls == 2 {
                // SetScheduled(false) from inside DoCommands.
                self.scheduled.set(false);
                (0, Error::DeferCommandUntilLater)
            } else {
                (1, Error::NoError)
            };
            if let Some(entries_processed) = entries_processed {
                *entries_processed = processed;
            }
            error
        }

        fn get_log_prefix(&self) -> &str {
            "test"
        }
    }

    #[test]
    fn unschedule_execution() {
        let mut fx = Fixture::new(5);
        let mut handler = UnscheduleHandler {
            scheduled: fx.service.scheduled_handle(),
            calls: 0,
        };

        // Command buffer processing should stop after 2 commands.
        fx.service.flush(4, &mut handler);
        assert_eq!(Error::NoError, fx.service.get_state().error);
        assert_eq!(1, fx.get());
        assert_eq!(4, fx.put());
        assert_eq!(2, handler.calls);
        assert!(!fx.service.scheduled());

        // Processing should continue after rescheduling.
        fx.service.set_scheduled(true);
        fx.service.flush(4, &mut handler);
        assert_eq!(Error::NoError, fx.service.get_state().error);
        assert_eq!(4, fx.get());
        assert_eq!(4, fx.put());
        assert_eq!(5, handler.calls);
        assert!(fx.service.scheduled());
    }
}
