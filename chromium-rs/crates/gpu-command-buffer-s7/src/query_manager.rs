// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/query_manager.h` and `.cc`.
//!
//! The manager keeps the queries of one context, the active queries by target,
//! and the queries that wait for their results. Each query writes its result
//! into a [`QuerySync`] in shared memory.
//!
//! The C++ queries point back to their manager. Here a query holds its manager
//! weakly, and the manager is also passed to the query methods that need it, so
//! that the manager's maps are not borrowed while a query runs. The GL calls,
//! the fence and the clock are the trait [`QueryEnvironment`], which the caller
//! supplies.

use std::cell::{Cell, RefCell};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::atomic::Ordering;

use chromium_base::time::{TimeDelta, TimeTicks};
use gpu_command_buffer_s1::buffer::Buffer;
use gpu_command_buffer_s3::common_cmd_format::QuerySync;
use gpu_command_buffer_s3::gl2_types::{GLenum, GLuint};
use ui_gl_s1::gl_bindings::{
    GL_COMMANDS_COMPLETED_CHROMIUM, GL_COMMANDS_ISSUED_CHROMIUM,
    GL_READBACK_SHADOW_COPIES_UPDATED_CHROMIUM,
};
use ui_gl_s3::gl_fence::{self, GlFence, GlFenceEnvironment};

/// The GL and the clock that the queries use. It also supplies the fence
/// environment, because `CommandsCompletedQuery` makes fences.
pub trait QueryEnvironment: GlFenceEnvironment {
    /// `glBeginQuery(target, id)`. The target has been adjusted.
    fn gl_begin_query(&self, target: GLenum, id: GLuint);

    /// `glEndQuery(target)`. The target has been adjusted.
    fn gl_end_query(&self, target: GLenum);

    /// `base::TimeTicks::Now()`.
    fn now(&self) -> TimeTicks;

    /// `AdjustTargetForEmulation(target)`: the target of the GL extension that
    /// emulates the query. It is the same target by default.
    fn adjust_target_for_emulation(&self, target: GLenum) -> GLenum {
        target
    }
}

/// The virtual methods of a `QueryManager::Query` subclass that is not one of
/// the base kinds. The GLES2 queries of `gles2_query_manager.cc` are of this
/// kind. Each method is the virtual method of the same name, for the query
/// `query`. A query that adds itself to the pending queue uses
/// [`Query::self_rc`].
pub trait QueryKind {
    /// `Begin()`.
    fn begin(&self, query: &Query, manager: &QueryManager);
    /// `End(submit_count)`.
    fn end(&self, query: &Query, manager: &QueryManager, submit_count: i32);
    /// `QueryCounter(submit_count)`.
    fn query_counter(&self, query: &Query, submit_count: i32);
    /// `Pause()`.
    fn pause(&self, query: &Query);
    /// `Resume()`.
    fn resume(&self, query: &Query);
    /// `Process(did_finish)`.
    fn process(&self, query: &Query, manager: &QueryManager, did_finish: bool);
    /// `Destroy(have_context)`.
    fn destroy(&self, query: &Query, have_context: bool);
}

/// The place of a query's [`QuerySync`] in shared memory. The C++ keeps a
/// pointer into the buffer; here the buffer and the offset are kept, and the
/// buffer keeps the memory alive.
///
/// The `QuerySync` has `process_count` at its offset and `result` at 4 bytes
/// past it, as in the packed C++ struct.
pub struct SyncSlot {
    buffer: Rc<Buffer>,
    offset: u32,
}

impl SyncSlot {
    /// Makes the place of a `QuerySync` at `offset` in `buffer`.
    pub fn new(buffer: Rc<Buffer>, offset: u32) -> Self {
        Self { buffer, offset }
    }

    /// The offset of the `QuerySync` in the buffer.
    pub fn offset(&self) -> u32 {
        self.offset
    }

    /// `sync->result = result`.
    pub fn set_result(&self, result: u64) {
        let Some(result_offset) = self.offset.checked_add(4) else {
            return;
        };
        self.buffer
            .write_bytes(result_offset, &result.to_ne_bytes());
    }

    /// `base::subtle::Release_Store(&sync->process_count, count)`. The count
    /// is an atomic word when the offset is aligned, as it is for every query
    /// sync that the decoder creates. Otherwise it is written as plain bytes.
    pub fn release_store_process_count(&self, count: i32) {
        if self.offset.is_multiple_of(4) {
            if let Some(word) = self.buffer.memory().get((self.offset / 4) as usize) {
                word.store(count, Ordering::Release);
                return;
            }
        }
        self.buffer.write_bytes(self.offset, &count.to_ne_bytes());
    }

    /// The `QuerySync` as it is in the buffer: the process count and the result.
    pub fn read(&self) -> Option<QuerySync> {
        let bytes = self.buffer.read_bytes(self.offset, 12)?;
        let mut process_count = [0u8; 4];
        let mut result = [0u8; 8];
        process_count.copy_from_slice(bytes.get(0..4)?);
        result.copy_from_slice(bytes.get(4..12)?);
        Some(QuerySync {
            process_count: i32::from_ne_bytes(process_count),
            result: u64::from_ne_bytes(result),
        })
    }
}

/// The state of a query, `QueryManager::Query::QueryState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QueryState {
    /// Has not been queried yet.
    Initialize,
    /// Query began but has not ended.
    Active,
    /// Query was active but is now paused.
    Paused,
    /// Query ended, waiting for result.
    Pending,
    /// Query received result.
    Finished,
}

/// The fields of the base `Query` class.
struct QueryBase {
    /// `submit_count_`.
    submit_count: i32,
    /// `query_state_`.
    query_state: QueryState,
    /// `deleted_`.
    deleted: bool,
    /// `callbacks_`: run when the result is available.
    callbacks: Vec<Box<dyn FnOnce()>>,
}

/// The state of a `CommandsIssuedQuery`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommandProcessingState {
    /// Used prior to receiving the Begin notification and after End which
    /// completes the query.
    NotStarted,
    /// Used when the query is active and the commands with the associated
    /// context are being processed.
    ProcessingCommands,
    /// Used when the query is active but the associated context has been
    /// de-scheduled.
    NotProcessingCommands,
}

/// The fields of a `CommandsIssuedQuery`.
struct CommandsIssuedState {
    command_processing_state: CommandProcessingState,
    elapsed_time: TimeDelta,
    begin_command_processing_time: TimeTicks,
}

impl CommandsIssuedState {
    /// `CommandsIssuedQuery(...)`, which calls `Reset()`.
    fn new() -> Self {
        Self {
            command_processing_state: CommandProcessingState::NotStarted,
            elapsed_time: TimeDelta::ZERO,
            begin_command_processing_time: TimeTicks::default(),
        }
    }

    /// `Reset()`.
    fn reset(&mut self) {
        self.command_processing_state = CommandProcessingState::NotStarted;
        self.begin_command_processing_time = TimeTicks::default();
        self.elapsed_time = TimeDelta::ZERO;
    }

    /// `BeginProcessingCommands()`.
    fn begin_processing_commands(&mut self, now: TimeTicks) {
        debug_assert_ne!(
            self.command_processing_state,
            CommandProcessingState::ProcessingCommands
        );
        debug_assert_eq!(self.begin_command_processing_time, TimeTicks::default());
        self.command_processing_state = CommandProcessingState::ProcessingCommands;
        self.begin_command_processing_time = now;
    }

    /// `EndProcessingCommands()`.
    fn end_processing_commands(&mut self, now: TimeTicks) {
        debug_assert_ne!(
            self.command_processing_state,
            CommandProcessingState::NotProcessingCommands
        );
        // The query may have been ended before all commands associated with the
        // context were processed.
        if self.command_processing_state == CommandProcessingState::NotStarted {
            return;
        }
        self.command_processing_state = CommandProcessingState::NotProcessingCommands;
        self.elapsed_time += now - self.begin_command_processing_time;
        self.begin_command_processing_time = TimeTicks::default();
    }
}

/// The fields of a `CommandsCompletedQuery`.
struct CommandsCompletedState {
    /// `fence_`.
    fence: Option<Box<dyn GlFence>>,
    /// `begin_time_`.
    begin_time: TimeTicks,
}

/// The kind of a query, which is the subclass of the C++ `Query`.
enum Kind {
    CommandsIssued(CommandsIssuedState),
    CommandsCompleted(CommandsCompletedState),
    /// A subclass of the C++ `Query` that is not one of the base kinds.
    Custom(Rc<dyn QueryKind>),
}

/// `QueryManager::Query`: one query, with its state and its result place.
///
/// The C++ class has virtual methods that the subclasses implement. Here the
/// two kinds are the [`Kind`] enum, and the methods match on it.
pub struct Query {
    /// `manager_`: the manager that made this query, held weakly.
    manager: Weak<QueryManager>,
    /// The query count of the manager that made this query.
    query_count: Rc<Cell<usize>>,
    /// `target_`.
    target: GLenum,
    /// `sync_`, in the shared memory of `buffer_`.
    sync: SyncSlot,
    base: RefCell<QueryBase>,
    kind: RefCell<Kind>,
    /// The query itself, held weakly, for the kinds that add it to a queue.
    self_ref: Weak<Query>,
}

impl Query {
    /// `Query(manager, target, buffer, sync)`, with the subclass state `kind`.
    /// It counts itself as a query of the manager.
    fn new(
        manager: Weak<QueryManager>,
        query_count: Rc<Cell<usize>>,
        target: GLenum,
        sync: SyncSlot,
        kind: Kind,
        self_ref: Weak<Query>,
    ) -> Self {
        start_tracking(&query_count);
        Self {
            manager,
            query_count,
            target,
            sync,
            base: RefCell::new(QueryBase {
                submit_count: 0,
                query_state: QueryState::Initialize,
                deleted: false,
                callbacks: Vec::new(),
            }),
            kind: RefCell::new(kind),
            self_ref,
        }
    }

    /// The kind of this query, if it is a [`Kind::Custom`] one.
    fn custom_kind(&self) -> Option<Rc<dyn QueryKind>> {
        match &*self.kind.borrow() {
            Kind::Custom(kind) => Some(Rc::clone(kind)),
            Kind::CommandsIssued(_) | Kind::CommandsCompleted(_) => None,
        }
    }

    /// The `Rc` of this query, if a strong reference to it is alive.
    pub fn self_rc(&self) -> Option<Rc<Query>> {
        self.self_ref.upgrade()
    }

    /// `manager()`: the manager that made this query, if it still exists.
    pub fn manager(&self) -> Option<Rc<QueryManager>> {
        self.manager.upgrade()
    }

    /// `target()`.
    pub fn target(&self) -> GLenum {
        self.target
    }

    /// `IsDeleted()`.
    pub fn is_deleted(&self) -> bool {
        self.base.borrow().deleted
    }

    /// `IsValid()`: it has a target and is not deleted.
    pub fn is_valid(&self) -> bool {
        self.target != 0 && !self.is_deleted()
    }

    /// `IsActive()`.
    pub fn is_active(&self) -> bool {
        self.state() == QueryState::Active
    }

    /// `IsPaused()`.
    pub fn is_paused(&self) -> bool {
        self.state() == QueryState::Paused
    }

    /// `IsPending()`.
    pub fn is_pending(&self) -> bool {
        self.state() == QueryState::Pending
    }

    /// `IsFinished()`.
    pub fn is_finished(&self) -> bool {
        self.state() == QueryState::Finished
    }

    /// `sync()`: the place of the result in shared memory.
    pub fn sync(&self) -> &SyncSlot {
        &self.sync
    }

    /// `submit_count()`.
    pub fn submit_count(&self) -> i32 {
        self.base.borrow().submit_count
    }

    /// `AddCallback(callback)`: runs `callback` when the result is available. It
    /// runs at once if the result is already there.
    pub fn add_callback(&self, callback: Box<dyn FnOnce()>) {
        // The callback runs with no borrow held, since it may use this query.
        let callback = {
            let mut base = self.base.borrow_mut();
            if base.query_state == QueryState::Pending {
                base.callbacks.push(callback);
                return;
            }
            callback
        };
        callback();
    }

    /// `Begin()`.
    pub fn begin(&self, manager: &QueryManager) {
        if let Some(kind) = self.custom_kind() {
            kind.begin(self, manager);
            return;
        }
        let now = manager.now();
        let mut kind = self.kind.borrow_mut();
        match &mut *kind {
            Kind::CommandsIssued(issued) => {
                debug_assert_eq!(
                    issued.command_processing_state,
                    CommandProcessingState::NotStarted
                );
                self.mark_as_active();
                issued.begin_processing_commands(now);
            }
            Kind::CommandsCompleted(completed) => {
                self.mark_as_active();
                completed.begin_time = now;
            }
            Kind::Custom(_) => {}
        }
    }

    /// `Pause()`: pauses an active query, to resume it later.
    pub fn pause(&self) {
        if let Some(kind) = self.custom_kind() {
            kind.pause(self);
            return;
        }
        self.mark_as_paused();
    }

    /// `Resume()`: resumes a paused query.
    pub fn resume(&self) {
        if let Some(kind) = self.custom_kind() {
            kind.resume(self);
            return;
        }
        self.mark_as_active();
    }

    /// `AddToPendingQueue(submit_count)`: the manager queues the query until its
    /// result is known.
    fn add_to_pending_queue(self: &Rc<Self>, submit_count: i32) {
        if let Some(manager) = self.manager() {
            manager.add_pending_query(self, submit_count);
        }
    }

    /// `BeginQueryHelper(target, id)`: `glBeginQuery` through the manager.
    pub fn begin_query_helper(&self, target: GLenum, id: GLuint) {
        if let Some(manager) = self.manager() {
            manager.begin_query_helper(target, id);
        }
    }

    /// `EndQueryHelper(target)`: `glEndQuery` through the manager.
    pub fn end_query_helper(&self, target: GLenum) {
        if let Some(manager) = self.manager() {
            manager.end_query_helper(target);
        }
    }

    /// `End(submit_count)`. The query waits for its result in the manager.
    pub fn end(self: &Rc<Self>, manager: &QueryManager, submit_count: i32) {
        if let Some(kind) = self.custom_kind() {
            kind.end(self, manager, submit_count);
            return;
        }
        match &mut *self.kind.borrow_mut() {
            Kind::CommandsIssued(_) => {}
            Kind::Custom(_) => {}
            Kind::CommandsCompleted(completed) => {
                let reset_supported = completed
                    .fence
                    .as_ref()
                    .is_some_and(|fence| fence.reset_supported());
                if reset_supported {
                    if let Some(fence) = completed.fence.as_ref() {
                        fence.reset_state();
                    }
                } else {
                    completed.fence = gl_fence::create(manager.environment());
                }
                debug_assert!(completed.fence.is_some());
            }
        }
        let is_commands_issued = matches!(&*self.kind.borrow(), Kind::CommandsIssued(_));
        if is_commands_issued {
            self.end_commands_issued(manager, submit_count);
        } else {
            self.add_to_pending_queue(submit_count);
        }
    }

    /// The `End()` of a `CommandsIssuedQuery`: the result is known now, since
    /// the query counts the commands that were processed.
    fn end_commands_issued(&self, manager: &QueryManager, submit_count: i32) {
        let now = manager.now();
        let elapsed = {
            let kind = self.kind.borrow();
            match &*kind {
                Kind::CommandsIssued(issued) => {
                    let mut elapsed = issued.elapsed_time;
                    if issued.begin_command_processing_time != TimeTicks::default() {
                        elapsed += now - issued.begin_command_processing_time;
                    }
                    elapsed
                }
                Kind::CommandsCompleted(_) | Kind::Custom(_) => TimeDelta::ZERO,
            }
        };
        self.mark_as_pending(submit_count);
        self.mark_as_completed(elapsed.in_micros() as u64);
        if let Kind::CommandsIssued(issued) = &mut *self.kind.borrow_mut() {
            issued.reset();
        }
    }

    /// `QueryCounter(submit_count)`. It is not supported by either kind of
    /// query, which the C++ reports as `NOTREACHED()`. Nothing is done here.
    pub fn query_counter(&self, submit_count: i32) {
        if let Some(kind) = self.custom_kind() {
            kind.query_counter(self, submit_count);
        }
    }

    /// `Process(did_finish)`. A `CommandsIssuedQuery` is not processed, which the
    /// C++ reports as `NOTREACHED()`. Nothing is done here.
    pub fn process(&self, manager: &QueryManager, did_finish: bool) {
        if let Some(kind) = self.custom_kind() {
            kind.process(self, manager, did_finish);
            return;
        }
        let (fence_not_done, begin_time) = {
            let kind = self.kind.borrow();
            match &*kind {
                Kind::CommandsIssued(_) | Kind::Custom(_) => return,
                Kind::CommandsCompleted(completed) => (
                    completed
                        .fence
                        .as_ref()
                        .is_some_and(|fence| !fence.has_completed()),
                    completed.begin_time,
                ),
            }
        };
        // `did_finish` guarantees that the GPU has passed the fence, but the
        // fence may not report it as completed.
        if !did_finish && fence_not_done {
            return;
        }
        let elapsed = manager.now() - begin_time;
        self.mark_as_completed(elapsed.in_micros() as u64);
    }

    /// `Destroy(have_context)`.
    pub fn destroy(&self, have_context: bool) {
        if let Some(kind) = self.custom_kind() {
            kind.destroy(self, have_context);
            return;
        }
        let deleted = self.is_deleted();
        let mut kind = self.kind.borrow_mut();
        match &mut *kind {
            Kind::CommandsIssued(_) => {
                if !deleted {
                    self.mark_as_deleted();
                }
            }
            Kind::Custom(_) => {}
            Kind::CommandsCompleted(completed) => {
                if have_context && !deleted {
                    let fence = completed.fence.take();
                    drop(fence);
                    self.mark_as_deleted();
                } else if let (Some(fence), false) = (completed.fence.as_ref(), have_context) {
                    fence.invalidate();
                }
            }
        }
    }

    /// `BeginProcessingCommands()`: only a `CommandsIssuedQuery` counts the time
    /// of the commands.
    pub fn begin_processing_commands(&self, manager: &QueryManager) {
        let now = manager.now();
        if let Kind::CommandsIssued(issued) = &mut *self.kind.borrow_mut() {
            issued.begin_processing_commands(now);
        }
    }

    /// `EndProcessingCommands()`: only a `CommandsIssuedQuery` counts the time
    /// of the commands.
    pub fn end_processing_commands(&self, manager: &QueryManager) {
        let now = manager.now();
        if let Kind::CommandsIssued(issued) = &mut *self.kind.borrow_mut() {
            issued.end_processing_commands(now);
        }
    }

    /// `state_` of the base class.
    fn state(&self) -> QueryState {
        self.base.borrow().query_state
    }

    /// `MarkAsDeleted()`.
    pub(crate) fn mark_as_deleted(&self) {
        self.base.borrow_mut().deleted = true;
    }

    /// `MarkAsActive()`.
    fn mark_as_active(&self) {
        let mut base = self.base.borrow_mut();
        debug_assert!(matches!(
            base.query_state,
            QueryState::Initialize | QueryState::Paused | QueryState::Finished
        ));
        base.query_state = QueryState::Active;
    }

    /// `MarkAsPaused()`.
    fn mark_as_paused(&self) {
        let mut base = self.base.borrow_mut();
        debug_assert_eq!(base.query_state, QueryState::Active);
        base.query_state = QueryState::Paused;
    }

    /// `MarkAsPending(submit_count)`.
    fn mark_as_pending(&self, submit_count: i32) {
        let mut base = self.base.borrow_mut();
        debug_assert_eq!(base.query_state, QueryState::Active);
        base.query_state = QueryState::Pending;
        base.submit_count = submit_count;
    }

    /// `MarkAsCompleted(result)`: stores the result, and runs the callbacks.
    fn mark_as_completed(&self, result: u64) {
        self.unmark_as_pending();
        self.sync.set_result(result);
        let submit_count = self.base.borrow().submit_count;
        self.sync.release_store_process_count(submit_count);
        self.run_callbacks();
    }

    /// `UnmarkAsPending()`.
    fn unmark_as_pending(&self) {
        let mut base = self.base.borrow_mut();
        debug_assert_eq!(base.query_state, QueryState::Pending);
        base.query_state = QueryState::Finished;
    }

    /// `RunCallbacks()`: the callbacks are taken out first, so that they can
    /// use this query.
    fn run_callbacks(&self) {
        let callbacks = std::mem::take(&mut self.base.borrow_mut().callbacks);
        for callback in callbacks {
            callback();
        }
    }
}

/// `QueryManager::StartTracking(query)`: counts one more query of the manager.
fn start_tracking(query_count: &Cell<usize>) {
    query_count.set(query_count.get().wrapping_add(1));
}

/// `QueryManager::StopTracking(query)`: counts one less query of the manager.
fn stop_tracking(query_count: &Cell<usize>) {
    query_count.set(query_count.get().wrapping_sub(1));
}

impl Drop for Query {
    /// `~Query()`: runs the outstanding callbacks, so that none is leaked, and
    /// stops counting the query.
    fn drop(&mut self) {
        self.run_callbacks();
        stop_tracking(&self.query_count);
    }
}

/// `gpu::QueryManager`: the queries of one context. The queries point back to
/// it weakly, so it is made in an `Rc`.
pub struct QueryManager {
    env: Rc<dyn QueryEnvironment>,
    /// `query_count_`: the queries alive that this manager made.
    query_count: Rc<Cell<usize>>,
    /// `queries_`: the queries by client ID.
    queries: RefCell<HashMap<GLuint, Rc<Query>>>,
    /// `generated_query_ids_`.
    generated_query_ids: RefCell<HashSet<GLuint>>,
    /// `active_queries_`: by target. A query is active until it ends.
    active_queries: RefCell<BTreeMap<GLenum, Rc<Query>>>,
    /// `pending_queries_`: the queries that wait for their result, in order.
    pending_queries: RefCell<VecDeque<Rc<Query>>>,
}

impl QueryManager {
    /// `QueryManager()`.
    pub fn new(env: Rc<dyn QueryEnvironment>) -> Rc<Self> {
        Rc::new(Self {
            env,
            query_count: Rc::new(Cell::new(0)),
            queries: RefCell::new(HashMap::new()),
            generated_query_ids: RefCell::new(HashSet::new()),
            active_queries: RefCell::new(BTreeMap::new()),
            pending_queries: RefCell::new(VecDeque::new()),
        })
    }

    /// The environment, for the queries.
    fn environment(&self) -> &dyn QueryEnvironment {
        &*self.env
    }

    /// The current time, as the queries read it.
    fn now(&self) -> TimeTicks {
        self.env.now()
    }

    /// `Destroy(have_context)`: destroys every query. It must be called before
    /// the manager is dropped.
    pub fn destroy(&self, have_context: bool) {
        // Each collection is taken out and dropped with no borrow held, since
        // dropping a query runs its callbacks.
        let active = std::mem::take(&mut *self.active_queries.borrow_mut());
        drop(active);
        let pending = std::mem::take(&mut *self.pending_queries.borrow_mut());
        drop(pending);
        loop {
            let next = {
                let mut queries = self.queries.borrow_mut();
                let key = queries.keys().next().copied();
                key.and_then(|key| queries.remove(&key))
            };
            match next {
                Some(query) => query.destroy(have_context),
                None => break,
            }
        }
    }

    /// `CreateQuery(target, client_id, buffer, sync)`. The `QuerySync` is at
    /// `sync_offset` in `buffer`. Returns `None` for a target that is not a
    /// query target, where the C++ reports `NOTREACHED()`. A client ID that is
    /// already used keeps its old query, and the new query is returned without
    /// being stored, as the C++ does.
    pub fn create_query(
        self: &Rc<Self>,
        target: GLenum,
        client_id: GLuint,
        buffer: Rc<Buffer>,
        sync_offset: u32,
    ) -> Option<Rc<Query>> {
        let sync = SyncSlot::new(buffer, sync_offset);
        let counter = Rc::clone(&self.query_count);
        let kind = match target {
            GL_COMMANDS_ISSUED_CHROMIUM => Kind::CommandsIssued(CommandsIssuedState::new()),
            GL_READBACK_SHADOW_COPIES_UPDATED_CHROMIUM | GL_COMMANDS_COMPLETED_CHROMIUM => {
                Kind::CommandsCompleted(CommandsCompletedState {
                    fence: None,
                    begin_time: TimeTicks::default(),
                })
            }
            _ => return None,
        };
        let query = Rc::new_cyclic(|weak| {
            Query::new(
                Rc::downgrade(self),
                counter,
                target,
                sync,
                kind,
                weak.clone(),
            )
        });
        let mut queries = self.queries.borrow_mut();
        match queries.entry(client_id) {
            Entry::Occupied(_) => debug_assert!(false, "the query ID is already used"),
            Entry::Vacant(entry) => {
                entry.insert(Rc::clone(&query));
            }
        }
        Some(query)
    }

    /// Makes a query of a [`QueryKind`] that is not one of the base kinds, and
    /// registers it under `client_id`, as `GLES2QueryManager::CreateQuery` does
    /// for its own targets. The `QuerySync` is at `sync_offset` in `buffer`.
    pub fn create_query_with_kind(
        self: &Rc<Self>,
        target: GLenum,
        client_id: GLuint,
        buffer: Rc<Buffer>,
        sync_offset: u32,
        kind: Rc<dyn QueryKind>,
    ) -> Rc<Query> {
        let sync = SyncSlot::new(buffer, sync_offset);
        let counter = Rc::clone(&self.query_count);
        let query = Rc::new_cyclic(|weak| {
            Query::new(
                Rc::downgrade(self),
                counter,
                target,
                sync,
                Kind::Custom(kind),
                weak.clone(),
            )
        });
        let mut queries = self.queries.borrow_mut();
        match queries.entry(client_id) {
            Entry::Occupied(_) => debug_assert!(false, "the query ID is already used"),
            Entry::Vacant(entry) => {
                entry.insert(Rc::clone(&query));
            }
        }
        query
    }

    /// `GetQuery(client_id)`.
    pub fn get_query(&self, client_id: GLuint) -> Option<Rc<Query>> {
        self.queries.borrow().get(&client_id).cloned()
    }

    /// `GetActiveQuery(target)`.
    pub fn get_active_query(&self, target: GLenum) -> Option<Rc<Query>> {
        self.active_queries.borrow().get(&target).cloned()
    }

    /// `RemoveQuery(client_id)`. The query is destroyed, and then removed from
    /// the manager. Its ID is also forgotten.
    pub fn remove_query(&self, client_id: GLuint) {
        let query = self.queries.borrow().get(&client_id).cloned();
        if let Some(query) = query {
            // Remove from the active queries if it is active.
            let active = self.active_queries.borrow().get(&query.target()).cloned();
            let is_active = active
                .as_ref()
                .is_some_and(|active| Rc::ptr_eq(active, &query));
            debug_assert_eq!(is_active, query.is_active());
            if is_active {
                let removed = self.active_queries.borrow_mut().remove(&query.target());
                drop(removed);
            }
            query.destroy(true);
            self.remove_pending_query(&query);
            query.mark_as_deleted();
            let removed = self.queries.borrow_mut().remove(&client_id);
            drop(removed);
        }
        self.generated_query_ids.borrow_mut().remove(&client_id);
    }

    /// `RemoveAllQueries()`: forgets every query, without destroying them.
    pub fn remove_all_queries(&self) {
        let queries = std::mem::take(&mut *self.queries.borrow_mut());
        drop(queries);
    }

    /// `BeginQuery(query)`.
    pub fn begin_query(&self, query: &Rc<Query>) {
        self.remove_pending_query(query);
        query.begin(self);
        self.active_queries
            .borrow_mut()
            .insert(query.target(), Rc::clone(query));
    }

    /// `EndQuery(query, submit_count)`.
    ///
    /// # Panics
    ///
    /// Panics if no query of the target of `query` is active, as the C++
    /// `CHECK` does.
    pub fn end_query(&self, query: &Rc<Query>, submit_count: i32) {
        self.remove_pending_query(query);
        // Remove from the active queries.
        let active = self.active_queries.borrow_mut().remove(&query.target());
        assert!(active.is_some(), "no query of this target is active");
        debug_assert!(active
            .as_ref()
            .is_some_and(|active| Rc::ptr_eq(active, query)));
        drop(active);
        query.end(self, submit_count);
    }

    /// `QueryCounter(query, submit_count)`.
    pub fn query_counter(&self, query: &Rc<Query>, submit_count: i32) {
        self.remove_pending_query(query);
        query.query_counter(submit_count);
    }

    /// `PauseQueries()`: pauses the active queries, for a virtual context
    /// switch.
    pub fn pause_queries(&self) {
        let queries: Vec<Rc<Query>> = self.active_queries.borrow().values().cloned().collect();
        for query in queries {
            if query.is_active() {
                query.pause();
                debug_assert!(query.is_paused());
            }
        }
    }

    /// `ResumeQueries()`: resumes the paused queries.
    pub fn resume_queries(&self) {
        let queries: Vec<Rc<Query>> = self.active_queries.borrow().values().cloned().collect();
        for query in queries {
            if query.is_paused() {
                query.resume();
                debug_assert!(query.is_active());
            }
        }
    }

    /// `BeginProcessingCommands()`.
    pub fn begin_processing_commands(&self) {
        let queries: Vec<Rc<Query>> = self.active_queries.borrow().values().cloned().collect();
        for query in queries {
            query.begin_processing_commands(self);
        }
    }

    /// `EndProcessingCommands()`.
    pub fn end_processing_commands(&self) {
        let queries: Vec<Rc<Query>> = self.active_queries.borrow().values().cloned().collect();
        for query in queries {
            query.end_processing_commands(self);
        }
    }

    /// `ProcessPendingQueries(did_finish)`. The queries are processed in order,
    /// and the first one that is still pending stops the others. `did_finish`
    /// is true when this is called for `glFinish()`.
    pub fn process_pending_queries(&self, did_finish: bool) {
        loop {
            let front = self.pending_queries.borrow().front().cloned();
            let Some(query) = front else {
                break;
            };
            query.process(self, did_finish);
            if query.is_pending() {
                break;
            }
            let popped = self.pending_queries.borrow_mut().pop_front();
            drop(popped);
        }
        // After glFinish() all the queries must be completed.
        debug_assert!(!did_finish || self.pending_queries.borrow().is_empty());
    }

    /// `HavePendingQueries()`.
    pub fn have_pending_queries(&self) -> bool {
        !self.pending_queries.borrow().is_empty()
    }

    /// `HaveActiveQueries()`: true if there are active queries, which includes
    /// those paused by a virtual context switch.
    pub fn have_active_queries(&self) -> bool {
        !self.active_queries.borrow().is_empty()
    }

    /// `GenQueries(n, queries)`: remembers the IDs in `queries`.
    pub fn gen_queries(&self, queries: &[GLuint]) {
        let mut generated = self.generated_query_ids.borrow_mut();
        for query in queries {
            generated.insert(*query);
        }
    }

    /// `IsValidQuery(id)`: true if the ID was made by `gen_queries`.
    pub fn is_valid_query(&self, id: GLuint) -> bool {
        self.generated_query_ids.borrow().contains(&id)
    }

    /// `AddPendingQuery(query, submit_count)`: adds a query to the queue of
    /// queries that wait for their result.
    pub fn add_pending_query(&self, query: &Rc<Query>, submit_count: i32) {
        debug_assert!(!query.is_deleted());
        self.remove_pending_query(query);
        query.mark_as_pending(submit_count);
        self.pending_queries
            .borrow_mut()
            .push_back(Rc::clone(query));
    }

    /// `RemovePendingQuery(query)`: takes the query out of the queue. A pending
    /// query is then completed with the result zero.
    pub fn remove_pending_query(&self, query: &Rc<Query>) {
        if query.is_pending() {
            let position = self
                .pending_queries
                .borrow()
                .iter()
                .position(|pending| Rc::ptr_eq(pending, query));
            if let Some(position) = position {
                let removed = self.pending_queries.borrow_mut().remove(position);
                drop(removed);
            }
            query.mark_as_completed(0);
        }
    }

    /// `BeginQueryHelper(target, id)`: `glBeginQuery` for the target of the
    /// emulation.
    pub fn begin_query_helper(&self, target: GLenum, id: GLuint) {
        let target = self.environment().adjust_target_for_emulation(target);
        self.env.gl_begin_query(target, id);
    }

    /// `EndQueryHelper(target)`: `glEndQuery` for the target of the emulation.
    pub fn end_query_helper(&self, target: GLenum) {
        let target = self.environment().adjust_target_for_emulation(target);
        self.env.gl_end_query(target);
    }
}

impl Drop for QueryManager {
    /// `~QueryManager()`: no query may be left, and no query may outlive the
    /// manager.
    ///
    /// # Panics
    ///
    /// Panics if a query made by this manager is still alive, as the C++ `CHECK`
    /// does.
    fn drop(&mut self) {
        debug_assert!(self.queries.borrow().is_empty());
        assert_eq!(
            self.query_count.get(),
            0,
            "a query outlives the manager that made it"
        );
    }
}

#[cfg(test)]
mod tests;
