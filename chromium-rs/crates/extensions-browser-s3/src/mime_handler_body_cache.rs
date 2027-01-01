// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/mime_handler/mime_handler_body_cache.{h,cc}`.
//!
//! The cache drains a data pipe into memory, optionally forwards the bytes to a
//! second pipe while they arrive, and replays the buffer into new pipes once the
//! source has ended. The state machine is the same as in the C++ (see the
//! comment on the class in the C++ header).
//!
//! The C++ runs on `mojo::SimpleWatcher`s and `mojo::DataPipeProducer`. The
//! pipes of `chromium-mojom` have no readiness signal, so the watchers are the
//! trait [`SimpleWatcher`], created by the trait [`MojoServices`]. The caller
//! supplies them, as the C++ supplies the watchers of its sequence. The pipe
//! ends are the traits [`PipeConsumer`] and [`PipeProducer`], which do the
//! reads and writes that the class makes. Callbacks of the watchers run on the
//! thread of the caller, and never inside the call that arms them.
//!
//! Differences from the C++:
//!
//! - `BeginReadData()` and `EndReadData()` are [`PipeConsumer::begin_read`] and
//!   [`PipeConsumer::end_read`]. `begin_read` returns a copy of the data that
//!   can be read now, and `end_read` takes the consumed prefix from the pipe.
//! - `scoped_refptr` is `Rc`. The cache is [`MimeHandlerBodyCache`], a handle to
//!   shared state. A callback that a watcher holds has a `Weak` to that state,
//!   so no cycle keeps the cache alive.
//! - The cap on cached bytes is per thread, set with
//!   [`set_max_cache_bytes_for_testing`]. The C++ global is per process. Tests
//!   run on several threads here, and one test's cap must not change another's.
//! - `SequencedTaskRunner::GetCurrentDefault()` is the [`TaskQueue`] given to
//!   [`MimeHandlerBodyCache::new`].
//! - `mojo::DataPipeProducer` with `mojo::StringDataSource` is a replay that
//!   writes the buffer into the replay pipe in chunks of at most
//!   [`DEFAULT_PIPE_CAPACITY`] bytes, and waits for `writable` between them. The
//!   replay keeps the cache alive until the last byte is written, as the C++
//!   bound callback does.
//! - `MojoResult` is the enum [`MojoResult`] of the values that the class tests.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;

#[cfg(test)]
mod tests;

/// The `MojoResult` values that the class tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MojoResult {
    /// `MOJO_RESULT_OK`.
    Ok,
    /// `MOJO_RESULT_SHOULD_WAIT`: nothing to read, or no room to write.
    ShouldWait,
    /// `MOJO_RESULT_FAILED_PRECONDITION`: the other end is closed.
    FailedPrecondition,
    /// `MOJO_RESULT_CANCELLED`: the watched handle was closed.
    Cancelled,
}

/// The part of `mojo::HandleSignalsState` that the class reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HandleSignalsState {
    /// `peer_closed()`: the other end of the pipe is closed.
    pub peer_closed: bool,
}

/// `kDefaultPipeCapacity`: the capacity of the forwarding and replay pipes.
/// It matches `network::kDefaultDataPipeAllocationSize`.
pub const DEFAULT_PIPE_CAPACITY: u32 = 512 * 1024;

/// The cap on bytes buffered for replay, 100 MiB, unless a test changes it.
pub const DEFAULT_MAX_CACHE_BYTES: usize = 100 * 1024 * 1024;

thread_local! {
    // `g_max_cache_bytes`. Per thread, see the module documentation.
    static MAX_CACHE_BYTES: Cell<usize> = const { Cell::new(DEFAULT_MAX_CACHE_BYTES) };
}

/// `base::AutoReset<size_t>`: restores the previous cap when it is dropped.
#[must_use]
pub struct MaxCacheBytesOverride {
    previous: usize,
}

impl Drop for MaxCacheBytesOverride {
    fn drop(&mut self) {
        MAX_CACHE_BYTES.with(|max| max.set(self.previous));
    }
}

/// `MimeHandlerBodyCache::SetMaxCacheBytesForTesting()`. The cap is changed
/// until the returned guard is dropped.
pub fn set_max_cache_bytes_for_testing(max_bytes: usize) -> MaxCacheBytesOverride {
    let previous = MAX_CACHE_BYTES.with(|max| max.replace(max_bytes));
    MaxCacheBytesOverride { previous }
}

fn max_cache_bytes() -> usize {
    MAX_CACHE_BYTES.with(Cell::get)
}

/// The consumer end of a data pipe, as the class uses it.
pub trait PipeConsumer {
    /// `BeginReadData()`: a copy of the data that can be read now, which is not
    /// taken from the pipe yet. `ShouldWait` if there is none and the producer
    /// is open, `FailedPrecondition` if there is none and it is closed.
    fn begin_read(&self) -> Result<Vec<u8>, MojoResult>;
    /// `EndReadData(consumed)`: takes the first `consumed` bytes from the pipe.
    fn end_read(&self, consumed: usize);
    /// Whether the producer is closed.
    fn peer_closed(&self) -> bool;
    /// Whether there is data to read now. Used by the watchers.
    fn is_readable(&self) -> bool;
}

/// The producer end of a data pipe, as the class uses it.
pub trait PipeProducer {
    /// `WriteData()`: writes as much of `data` as fits, and returns the count.
    /// `ShouldWait` if there is no room, `FailedPrecondition` if the consumer is
    /// closed.
    fn write(&self, data: &[u8]) -> Result<usize, MojoResult>;
    /// Whether the consumer is closed.
    fn peer_closed(&self) -> bool;
    /// Whether there is room to write now. Used by the watchers.
    fn is_writable(&self) -> bool;
}

/// The handle that a watcher watches.
#[derive(Clone)]
pub enum WatchedHandle {
    /// A consumer end. Watched for `Readable` and `PeerClosed`.
    Consumer(Rc<dyn PipeConsumer>),
    /// A producer end. Watched for `Writable` and `PeerClosed`.
    Producer(Rc<dyn PipeProducer>),
}

/// The signal that a watcher waits for, `MOJO_HANDLE_SIGNAL_*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// `MOJO_HANDLE_SIGNAL_READABLE`.
    Readable,
    /// `MOJO_HANDLE_SIGNAL_WRITABLE`.
    Writable,
    /// `MOJO_HANDLE_SIGNAL_PEER_CLOSED`.
    PeerClosed,
}

/// `mojo::SimpleWatcher` with the `MANUAL` arming policy. The watcher fires once
/// each time it is armed and the signal holds. It does not fire again until it
/// is armed.
pub trait SimpleWatcher {
    /// `ArmOrNotify()`. If the signal holds now, the callback runs later and the
    /// watcher is disarmed.
    fn arm_or_notify(&self);
    /// `Cancel()`. The callback does not run again.
    fn cancel(&self);
}

/// The `mojo` functions that the class calls: data pipe creation and watching.
pub trait MojoServices {
    /// `mojo::CreateDataPipe(capacity, producer, consumer)`. `None` if it fails.
    fn create_data_pipe(
        &self,
        capacity: u32,
    ) -> Option<(Rc<dyn PipeProducer>, Rc<dyn PipeConsumer>)>;

    /// `SimpleWatcher::Watch()`. The watcher is not armed yet. Its callback gets
    /// the result and the signals state.
    fn watch(
        &self,
        handle: WatchedHandle,
        signal: Signal,
        callback: Box<dyn FnMut(MojoResult, HandleSignalsState)>,
    ) -> Rc<dyn SimpleWatcher>;
}

/// The callback of [`MimeHandlerBodyCache::create_pipe_async`]. It gets an
/// invalid handle (`None`) if the cache is abandoned.
pub type CreatePipeCallback = Box<dyn FnOnce(Option<Rc<dyn PipeConsumer>>)>;

/// The state of the drain. `State::Caching` is `kCaching`, and so on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Caching,
    Complete,
    ForwardOnly,
    Stopped,
}

/// The continuation after a source chunk (`NextAction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NextAction {
    None,
    ReadSource,
    FlushStaging,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SourceReadResult {
    consumed: usize,
    next_action: NextAction,
}

/// The outcome of pushing bytes into the forwarding pipe (`ForwardResult`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ForwardResult {
    Drained,
    Backpressured,
    PeerGone,
}

type Handle = Rc<RefCell<Core>>;

struct Core {
    services: Rc<dyn MojoServices>,
    queue: TaskQueue,
    source: Option<Rc<dyn PipeConsumer>>,
    source_watcher: Option<Rc<dyn SimpleWatcher>>,
    buffer: Vec<u8>,
    state: State,
    forwarding_producer: Option<Rc<dyn PipeProducer>>,
    forwarding_watcher: Option<Rc<dyn SimpleWatcher>>,
    forwarding_peer_watcher: Option<Rc<dyn SimpleWatcher>>,
    forwarding_offset: usize,
    staging: Vec<u8>,
    staging_offset: usize,
    create_pipe_callbacks: Vec<CreatePipeCallback>,
}

thread_local! {
    // The replays that are running. Each one is removed when its last byte is
    // written, which releases the cache it holds.
    static REPLAYS: RefCell<Vec<Rc<RefCell<Replay>>>> = const { RefCell::new(Vec::new()) };
}

/// `MimeHandlerBodyCache`: a handle to the cache. Cloning the handle shares the
/// cache, as `scoped_refptr` does.
#[derive(Clone)]
pub struct MimeHandlerBodyCache {
    core: Handle,
}

impl MimeHandlerBodyCache {
    /// `MimeHandlerBodyCache()`: an empty cache that is not reading anything.
    pub fn new(queue: &TaskQueue, services: Rc<dyn MojoServices>) -> Self {
        Self {
            core: Rc::new(RefCell::new(Core {
                services,
                queue: queue.clone(),
                source: None,
                source_watcher: None,
                buffer: Vec::new(),
                state: State::Caching,
                forwarding_producer: None,
                forwarding_watcher: None,
                forwarding_peer_watcher: None,
                forwarding_offset: 0,
                staging: Vec::new(),
                staging_offset: 0,
                create_pipe_callbacks: Vec::new(),
            })),
        }
    }

    /// `MimeHandlerBodyCache::Create()`. Creates a cache that drains `source`.
    /// If `out_forwarding_pipe` is given, the cache also forwards live bytes
    /// into a new consumer pipe, which is stored there. If that pipe cannot be
    /// created, `source` is stored there instead, and `None` is returned. Returns
    /// `None` if `source` is absent.
    pub fn create(
        queue: &TaskQueue,
        services: Rc<dyn MojoServices>,
        source: Option<Rc<dyn PipeConsumer>>,
        out_forwarding_pipe: Option<&mut Option<Rc<dyn PipeConsumer>>>,
    ) -> Option<Self> {
        let source = source?;
        let cache = Self::new(queue, services);
        if let Some(out) = out_forwarding_pipe {
            match initialize_forwarding(&cache.core) {
                Some(consumer) => *out = Some(consumer),
                None => {
                    // Hand `source` back so the caller can still use it.
                    *out = Some(source);
                    return None;
                }
            }
        }
        start_reading(&cache.core, source);
        Some(cache)
    }

    /// `is_complete()`: the source has been fully drained.
    pub fn is_complete(&self) -> bool {
        self.core.borrow().state == State::Complete
    }

    /// `is_abandoned()`: the response was over the cap. The buffer was released
    /// and the fallback path must fetch the body again.
    pub fn is_abandoned(&self) -> bool {
        matches!(
            self.core.borrow().state,
            State::ForwardOnly | State::Stopped
        )
    }

    /// `cached_size()`: the number of cached bytes.
    pub fn cached_size(&self) -> usize {
        self.core.borrow().buffer.len()
    }

    /// `CreatePipe()`: a new consumer with the cached data. `None` if the source
    /// is not fully drained yet, or if a pipe cannot be created.
    pub fn create_pipe(&self) -> Option<Rc<dyn PipeConsumer>> {
        create_pipe(&self.core)
    }

    /// `CreatePipeAsync()`: runs `callback` once the cache is ready, whether it
    /// filled or was abandoned. The callback gets `None` if it was abandoned.
    pub fn create_pipe_async(&self, callback: CreatePipeCallback) {
        let (queue, caching) = {
            let mut core = self.core.borrow_mut();
            core.create_pipe_callbacks.push(callback);
            (core.queue.clone(), core.state == State::Caching)
        };
        if caching {
            // The drain answers the request when it ends.
            return;
        }
        let weak = Rc::downgrade(&self.core);
        let _ = queue.post(move || {
            if let Some(core) = weak.upgrade() {
                maybe_run_pending_create_pipe_callbacks(&core);
            }
        });
    }
}

/// `InitializeForwarding()`. Creates the forwarding pipe and returns its
/// consumer end. `None` if the pipe cannot be created.
fn initialize_forwarding(core: &Handle) -> Option<Rc<dyn PipeConsumer>> {
    let services = core.borrow().services.clone();
    let (producer, consumer) = services.create_data_pipe(DEFAULT_PIPE_CAPACITY)?;

    let weak = Rc::downgrade(core);
    let writable = services.watch(
        WatchedHandle::Producer(producer.clone()),
        Signal::Writable,
        Box::new(move |result, state| {
            if let Some(core) = weak.upgrade() {
                on_forwarding_pipe_writable(&core, result, state);
            }
        }),
    );
    // Armed only once: a peer can only close once, and the handler always tears
    // the forwarding pipe down.
    let weak = Rc::downgrade(core);
    let peer_closed = services.watch(
        WatchedHandle::Producer(producer.clone()),
        Signal::PeerClosed,
        Box::new(move |result, state| {
            if let Some(core) = weak.upgrade() {
                on_forwarding_peer_closed(&core, result, state);
            }
        }),
    );
    peer_closed.arm_or_notify();

    let mut state = core.borrow_mut();
    state.forwarding_producer = Some(producer);
    state.forwarding_watcher = Some(writable);
    state.forwarding_peer_watcher = Some(peer_closed);
    Some(consumer)
}

/// `StartReading()`. Takes ownership of `source` and starts pumping it.
fn start_reading(core: &Handle, source: Rc<dyn PipeConsumer>) {
    let services = core.borrow().services.clone();
    let weak = Rc::downgrade(core);
    let watcher = services.watch(
        WatchedHandle::Consumer(source.clone()),
        Signal::Readable,
        Box::new(move |result, state| {
            if let Some(core) = weak.upgrade() {
                on_source_readable(&core, result, state);
            }
        }),
    );
    {
        let mut state = core.borrow_mut();
        state.source = Some(source);
        state.source_watcher = Some(watcher.clone());
    }
    watcher.arm_or_notify();
}

/// Stops a watcher. The watcher is dropped when the last reference goes, which
/// releases the handle that it holds.
fn stop_watcher(watcher: Option<Rc<dyn SimpleWatcher>>) {
    if let Some(watcher) = watcher {
        watcher.cancel();
    }
}

fn arm_source(core: &Handle) {
    let watcher = core.borrow().source_watcher.clone();
    if let Some(watcher) = watcher {
        watcher.arm_or_notify();
    }
}

fn arm_forwarding_writable(core: &Handle) {
    let watcher = core.borrow().forwarding_watcher.clone();
    if let Some(watcher) = watcher {
        watcher.arm_or_notify();
    }
}

/// `OnSourceReadable()`. Reads the next chunk, dispatches it, ends the read and
/// runs the continuation. Then runs the pending `CreatePipeAsync` callbacks.
fn on_source_readable(core: &Handle, result: MojoResult, _state: HandleSignalsState) {
    if result != MojoResult::Ok {
        on_source_done(core);
    } else {
        let source = core.borrow().source.clone();
        if let Some(source) = source {
            match source.begin_read() {
                Err(MojoResult::ShouldWait) => {
                    // Nothing yet: wait for the next signal. The pending callbacks
                    // are not run here, as in the C++.
                    arm_source(core);
                    return;
                }
                Err(_) => on_source_done(core),
                Ok(data) => {
                    // `data` is only valid until `end_read()`; the handler
                    // consumes it before that.
                    let dispatch = handle_source_bytes(core, &data);
                    source.end_read(dispatch.consumed);
                    run_next_action(core, dispatch.next_action);
                }
            }
        }
    }

    // Keep this last: a callback may drop the last reference to the cache.
    maybe_run_pending_create_pipe_callbacks(core);
}

/// `HandleSourceBytes()`. Dispatches one chunk by state.
///
/// # Panics
///
/// Panics if the source delivers data in the states `Complete` or `Stopped`,
/// where the class has no source to read (`NOTREACHED`).
fn handle_source_bytes(core: &Handle, data: &[u8]) -> SourceReadResult {
    let state = core.borrow().state;
    match state {
        State::Caching => handle_caching_bytes(core, data),
        State::ForwardOnly => handle_forward_only_bytes(core, data),
        State::Complete | State::Stopped => unreachable!("source read in a finished state"),
    }
}

/// `RunNextAction()`.
fn run_next_action(core: &Handle, action: NextAction) {
    match action {
        NextAction::None => {}
        NextAction::ReadSource => arm_source(core),
        // The unconsumed chunk is still in the source pipe; source reads resume
        // once the backlog drains.
        NextAction::FlushStaging => flush_staging(core),
        NextAction::Stop => enter_stopped(core),
    }
}

/// `OnSourceDone()`. Handles source EOF, or a broken source pipe, which is
/// treated the same way.
///
/// # Panics
///
/// Panics if the staging buffer is not empty in `ForwardOnly`, as the C++
/// `CHECK` does.
fn on_source_done(core: &Handle) {
    let watcher = core.borrow_mut().source_watcher.take();
    stop_watcher(watcher);
    let source = core.borrow_mut().source.take();
    drop(source);

    let state = core.borrow().state;
    match state {
        State::Caching => {
            core.borrow_mut().state = State::Complete;
            let forwarding = core.borrow().forwarding_producer.is_some();
            if forwarding {
                // Flushes the tail; the producer closes once everything has
                // been written, signalling EOF to the live consumer.
                write_pending_to_forwarding(core);
            }
        }
        State::ForwardOnly => {
            // Source reads pause while the backlog is in flight, so EOF can only
            // be observed with an empty staging buffer.
            assert!(core.borrow().staging.is_empty(), "staging must be drained");
            enter_stopped(core);
        }
        State::Complete | State::Stopped => unreachable!("source done in a finished state"),
    }
}

/// `MaybeRunPendingCreatePipeCallbacks()`. Runs the queued callbacks once the
/// cache is no longer caching. The cache is kept alive until they have run.
fn maybe_run_pending_create_pipe_callbacks(core: &Handle) {
    {
        let state = core.borrow();
        if state.state == State::Caching || state.create_pipe_callbacks.is_empty() {
            return;
        }
    }

    // A callback can drop the last reference to the cache, so hold one until
    // every queued callback has run.
    let keep_alive = core.clone();
    let callbacks = std::mem::take(&mut core.borrow_mut().create_pipe_callbacks);
    for callback in callbacks {
        callback(create_pipe(&keep_alive));
    }
}

/// `HandleCachingBytes()`.
fn handle_caching_bytes(core: &Handle, data: &[u8]) -> SourceReadResult {
    let over_cap = {
        let state = core.borrow();
        state.buffer.len().saturating_add(data.len()) > max_cache_bytes()
    };
    if over_cap {
        // Response exceeds the cap: replay is abandoned, and `is_complete()`
        // stays false so the fallback path refetches from the network.
        let has_forwarding = core.borrow().forwarding_producer.is_some();
        if !has_forwarding {
            // No live consumer needs the remaining bytes either.
            let mut state = core.borrow_mut();
            state.buffer.clear();
            state.buffer.shrink_to_fit();
            return SourceReadResult {
                consumed: data.len(),
                next_action: NextAction::Stop,
            };
        }
        // A live consumer still needs the body. The cached buffer becomes the
        // staged backlog as it is; the chunk stays unconsumed in the source pipe
        // and is read again once the backlog drains.
        let mut state = core.borrow_mut();
        state.state = State::ForwardOnly;
        state.staging = std::mem::take(&mut state.buffer);
        state.staging_offset = state.forwarding_offset;
        return SourceReadResult {
            consumed: 0,
            next_action: NextAction::FlushStaging,
        };
    }

    core.borrow_mut().buffer.extend_from_slice(data);
    let forwarding = core.borrow().forwarding_producer.is_some();
    if forwarding {
        write_pending_to_forwarding(core);
    }
    SourceReadResult {
        consumed: data.len(),
        next_action: NextAction::ReadSource,
    }
}

/// `HandleForwardOnlyBytes()`. Forwards `data` straight from the source.
///
/// # Panics
///
/// Panics if the staging buffer is not empty, as the C++ `CHECK` does.
fn handle_forward_only_bytes(core: &Handle, data: &[u8]) -> SourceReadResult {
    assert!(core.borrow().staging.is_empty(), "staging must be drained");
    let producer = core.borrow().forwarding_producer.clone();
    let Some(producer) = producer else {
        return SourceReadResult {
            consumed: 0,
            next_action: NextAction::Stop,
        };
    };
    let mut offset = 0;
    match forward_bytes(producer.as_ref(), data, &mut offset) {
        ForwardResult::PeerGone => SourceReadResult {
            consumed: offset,
            next_action: NextAction::Stop,
        },
        ForwardResult::Drained => SourceReadResult {
            consumed: offset,
            next_action: NextAction::ReadSource,
        },
        ForwardResult::Backpressured => {
            // The writable watcher is armed; the unread bytes stay in the source.
            arm_forwarding_writable(core);
            SourceReadResult {
                consumed: offset,
                next_action: NextAction::None,
            }
        }
    }
}

/// `ForwardBytes()`: writes `pending` from `offset` onwards, and advances
/// `offset` past the accepted bytes. Does not arm the watcher: the caller does.
fn forward_bytes(producer: &dyn PipeProducer, pending: &[u8], offset: &mut usize) -> ForwardResult {
    while *offset < pending.len() {
        let rest = pending.get(*offset..).unwrap_or(&[]);
        match producer.write(rest) {
            Ok(0) => return ForwardResult::Backpressured,
            Ok(written) => *offset = offset.saturating_add(written),
            Err(MojoResult::ShouldWait) => return ForwardResult::Backpressured,
            Err(_) => return ForwardResult::PeerGone,
        }
    }
    ForwardResult::Drained
}

/// `WritePendingToForwarding()`. Flushes the buffered bytes that have not been
/// written to the forwarding pipe yet.
fn write_pending_to_forwarding(core: &Handle) {
    let producer = core.borrow().forwarding_producer.clone();
    let Some(producer) = producer else {
        return;
    };

    // The buffer is taken out while the pipe is written, so that no borrow of
    // the cache is held during the call.
    let (buffer, mut offset) = {
        let mut state = core.borrow_mut();
        (std::mem::take(&mut state.buffer), state.forwarding_offset)
    };
    let result = forward_bytes(producer.as_ref(), &buffer, &mut offset);
    {
        let mut state = core.borrow_mut();
        state.buffer = buffer;
        state.forwarding_offset = offset;
    }

    match result {
        ForwardResult::Backpressured => {
            arm_forwarding_writable(core);
            return;
        }
        ForwardResult::PeerGone => {
            // The consumer went away; keep caching for the fallback replay.
            close_forwarding(core);
            return;
        }
        ForwardResult::Drained => {}
    }

    if core.borrow().state == State::Complete {
        close_forwarding(core);
    }
}

/// `FlushStaging()`. Writes the staged backlog. Source reads resume only once the
/// whole backlog has been accepted.
///
/// # Panics
///
/// Panics unless the state is `ForwardOnly`, as the C++ `CHECK` does.
fn flush_staging(core: &Handle) {
    assert!(
        core.borrow().state == State::ForwardOnly,
        "flush only in ForwardOnly"
    );
    let producer = core.borrow().forwarding_producer.clone();
    let Some(producer) = producer else {
        enter_stopped(core);
        return;
    };

    let (staging, mut offset) = {
        let mut state = core.borrow_mut();
        (std::mem::take(&mut state.staging), state.staging_offset)
    };
    let result = forward_bytes(producer.as_ref(), &staging, &mut offset);
    {
        let mut state = core.borrow_mut();
        state.staging = staging;
        state.staging_offset = offset;
    }

    match result {
        ForwardResult::Backpressured => {
            arm_forwarding_writable(core);
            return;
        }
        ForwardResult::PeerGone => {
            enter_stopped(core);
            return;
        }
        ForwardResult::Drained => {}
    }

    // The backlog has been handed to the pipe; release its memory before source
    // reads resume. It can be as large as the cap.
    {
        let mut state = core.borrow_mut();
        state.staging.clear();
        state.staging.shrink_to_fit();
        state.staging_offset = 0;
    }
    arm_source(core);
}

/// `OnForwardingPipeWritable()`.
fn on_forwarding_pipe_writable(core: &Handle, result: MojoResult, state: HandleSignalsState) {
    if result != MojoResult::Ok || state.peer_closed {
        on_forwarding_gone(core);
        return;
    }

    let current = core.borrow().state;
    match current {
        State::Caching | State::Complete => write_pending_to_forwarding(core),
        State::ForwardOnly => {
            let has_staging = !core.borrow().staging.is_empty();
            if has_staging {
                flush_staging(core);
            } else {
                // Back-pressure hit on a direct forward: the bytes are still in
                // the source pipe, so resume reading it.
                arm_source(core);
            }
        }
        State::Stopped => unreachable!("forwarding writable after stop"),
    }
}

/// `OnForwardingPeerClosed()`. Armed once at creation, so that a disconnect is
/// noticed even while no write is pending.
fn on_forwarding_peer_closed(core: &Handle, result: MojoResult, _state: HandleSignalsState) {
    if result == MojoResult::Cancelled {
        // The watched handle was closed locally; not a disconnect.
        return;
    }
    on_forwarding_gone(core);
}

/// `OnForwardingGone()`. Before the overflow the cache keeps buffering for the
/// replay. After it, nothing needs the remaining bytes, so everything stops.
///
/// # Panics
///
/// Panics in the state `Stopped`, as the C++ `NOTREACHED` does.
fn on_forwarding_gone(core: &Handle) {
    let state = core.borrow().state;
    match state {
        State::Caching | State::Complete => close_forwarding(core),
        State::ForwardOnly => enter_stopped(core),
        State::Stopped => unreachable!("forwarding gone after stop"),
    }
}

/// `CloseForwarding()`. The watchers are cancelled before the producer is
/// released, so that neither sees the local close.
fn close_forwarding(core: &Handle) {
    let (writable, peer_closed) = {
        let mut state = core.borrow_mut();
        (
            state.forwarding_watcher.take(),
            state.forwarding_peer_watcher.take(),
        )
    };
    stop_watcher(writable);
    stop_watcher(peer_closed);
    let producer = core.borrow_mut().forwarding_producer.take();
    drop(producer);
}

/// `EnterStopped()`. Releases all pipes, watchers and staged bytes.
fn enter_stopped(core: &Handle) {
    {
        let mut state = core.borrow_mut();
        state.state = State::Stopped;
        state.staging.clear();
        state.staging.shrink_to_fit();
        state.staging_offset = 0;
    }
    close_forwarding(core);
    let watcher = core.borrow_mut().source_watcher.take();
    stop_watcher(watcher);
    let source = core.borrow_mut().source.take();
    drop(source);
}

/// `CreatePipe()`.
fn create_pipe(core: &Handle) -> Option<Rc<dyn PipeConsumer>> {
    let (services, complete) = {
        let state = core.borrow();
        (state.services.clone(), state.state == State::Complete)
    };
    if !complete {
        return None;
    }

    let (producer, consumer) = services.create_data_pipe(DEFAULT_PIPE_CAPACITY)?;

    if core.borrow().buffer.is_empty() {
        // Nothing to replay; dropping the producer gives the consumer EOF.
        return Some(consumer);
    }

    replay_start(core, producer);
    Some(consumer)
}

/// One replay of the buffer into a replay pipe (`mojo::DataPipeProducer`).
struct Replay {
    // Keeps the cache, and with it `buffer`, alive until the replay is done.
    cache: Handle,
    producer: Option<Rc<dyn PipeProducer>>,
    offset: usize,
    watcher: Option<Rc<dyn SimpleWatcher>>,
}

fn replay_start(cache: &Handle, producer: Rc<dyn PipeProducer>) {
    let services = cache.borrow().services.clone();
    let replay = Rc::new(RefCell::new(Replay {
        cache: cache.clone(),
        producer: Some(producer.clone()),
        offset: 0,
        watcher: None,
    }));
    REPLAYS.with(|replays| replays.borrow_mut().push(replay.clone()));

    let weak = Rc::downgrade(&replay);
    let watcher = services.watch(
        WatchedHandle::Producer(producer),
        Signal::Writable,
        Box::new(move |result, state| {
            if let Some(replay) = weak.upgrade() {
                replay_on_writable(&replay, result, state);
            }
        }),
    );
    replay.borrow_mut().watcher = Some(watcher);
    replay_step(&replay);
}

fn replay_on_writable(replay: &Rc<RefCell<Replay>>, result: MojoResult, state: HandleSignalsState) {
    if result != MojoResult::Ok || state.peer_closed {
        replay_finish(replay);
    } else {
        replay_step(replay);
    }
}

/// Writes as much of the buffer as the pipe accepts. Arms the writable watcher
/// when the pipe is full, and finishes when the last byte is written.
fn replay_step(replay: &Rc<RefCell<Replay>>) {
    loop {
        let (cache, producer, offset) = {
            let state = replay.borrow();
            (state.cache.clone(), state.producer.clone(), state.offset)
        };
        let Some(producer) = producer else {
            return;
        };
        let chunk = {
            let cache = cache.borrow();
            let end = offset
                .saturating_add(DEFAULT_PIPE_CAPACITY as usize)
                .min(cache.buffer.len());
            cache.buffer.get(offset..end).map(<[u8]>::to_vec)
        };
        let Some(chunk) = chunk.filter(|chunk| !chunk.is_empty()) else {
            replay_finish(replay);
            return;
        };
        match producer.write(&chunk) {
            Ok(written) if written > 0 => {
                let mut state = replay.borrow_mut();
                state.offset = state.offset.saturating_add(written);
            }
            Err(MojoResult::ShouldWait) | Ok(_) => {
                let watcher = replay.borrow().watcher.clone();
                if let Some(watcher) = watcher {
                    watcher.arm_or_notify();
                }
                return;
            }
            Err(_) => {
                replay_finish(replay);
                return;
            }
        }
    }
}

/// Ends a replay: cancels its watcher, closes its producer, and releases it.
fn replay_finish(replay: &Rc<RefCell<Replay>>) {
    let watcher = replay.borrow_mut().watcher.take();
    stop_watcher(watcher);
    let producer = replay.borrow_mut().producer.take();
    drop(producer);
    let removed = REPLAYS.with(|replays| {
        let mut replays = replays.borrow_mut();
        let index = replays.iter().position(|r| Rc::ptr_eq(r, replay));
        index.map(|index| replays.remove(index))
    });
    // The replay holds the cache. Release it outside every borrow.
    drop(removed);
}
