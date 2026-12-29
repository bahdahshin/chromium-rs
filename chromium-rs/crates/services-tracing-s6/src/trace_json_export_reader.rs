// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/trace_json_export_reader.{h,cc}`.
//!
//! The reader bridges a stopped `TracingSessionHost::ReadBuffers()` stream
//! through a dedicated `TraceJsonExporter`. The JSON chunks that the exporter
//! writes go to `on_data`, and one final status goes to `on_complete`.
//!
//! The reader treats the exporter as untrusted. It aborts when `ExportJson()`
//! reports failure or the exporter disconnects. It caps the total JSON output,
//! and it bounds the export and the wait for the end of the JSON stream with
//! timers.
//!
//! ## Differences from the C++
//!
//! - The C++ uses the current sequence for its mojo pipes, its timer and its
//!   `mojo::DataPipeDrainer`. The Rust port takes these from a
//!   [`ReaderContext`]: the [`TaskQueue`] that the pipes and the timers run on,
//!   and a [`DataPipeDrainerFactory`] that starts the drainer. The drainer is
//!   not ported, since the data pipes of `chromium-mojom` have no readiness
//!   signal, so the caller supplies it.
//! - `Start()` and `StartForTesting()` return a `Box`, as `unique_ptr` does.
//!   The state is shared with the callbacks through `Rc` and `Weak`, so
//!   destroying the reader drops the state at once, and no callback runs after
//!   that.
//! - The process-global exporter binder must be `Send` and `Sync`, because it
//!   is stored in a `static`. The binder of `StartForTesting()` is not stored,
//!   so it can hold `Rc`s. These are two types: [`SharedExporterBinder`] and
//!   [`ExporterBinder`].
//! - The log messages of the C++ are not kept.
//! - The data pipes have the capacity that Mojo uses for a null options
//!   pointer, 64 KiB. `CreateDataPipe` cannot fail here, so the C++ failure
//!   branches are not reachable.
//! - `CHECK(session_host)` is implied by the `&dyn TracingSessionHost`
//!   argument, which cannot be null.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex, PoisonError};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{data_pipe, pipe, DataPipeConsumer, PendingReceiver, Remote};
use chromium_mojom::services::tracing::public::mojom::perfetto_service::TracingSessionHost;
use chromium_mojom::services::tracing::public::mojom::trace_json_exporter::TraceJsonExporter;
use services_network_s4::empty_url_loader_client::{
    DataPipeDrainer, DataPipeDrainerClient, DataPipeDrainerFactory,
};

/// The capacity of the data pipes: Mojo's default for a null options pointer
/// (`kDefaultCapacity` in `mojo/core/core_ipcz.cc`).
const DATA_PIPE_CAPACITY: usize = 64 * 1024;

/// The binder of the process-global exporter. It is stored in a `static`, so
/// it is `Send` and `Sync`. Set it with
/// [`TraceJsonExportReader::set_exporter_binder`].
pub type SharedExporterBinder = Arc<dyn Fn(PendingReceiver<dyn TraceJsonExporter>) + Send + Sync>;

/// `TraceJsonExportReader::ExporterBinder`, for [`TraceJsonExportReader::start_for_testing`].
/// It is not stored, so it can hold `Rc`s.
pub type ExporterBinder = Rc<dyn Fn(PendingReceiver<dyn TraceJsonExporter>)>;

/// `TraceJsonExportReader::OnDataCallback`.
pub type OnDataCallback = Box<dyn Fn(&[u8])>;

/// `TraceJsonExportReader::OnCompleteCallback`.
pub type OnCompleteCallback = Box<dyn FnOnce(bool)>;

/// The process-global exporter binder, guarded by a lock.
static GLOBAL_EXPORTER_BINDER: Mutex<Option<SharedExporterBinder>> = Mutex::new(None);

/// `TraceJsonExportReader::Limits`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_output_bytes: usize,
    pub export_timeout: TimeDelta,
    pub post_export_drain_timeout: TimeDelta,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_output_bytes: TraceJsonExportReader::DEFAULT_MAX_OUTPUT_BYTES,
            export_timeout: TraceJsonExportReader::DEFAULT_EXPORT_TIMEOUT,
            post_export_drain_timeout: TraceJsonExportReader::DEFAULT_POST_EXPORT_DRAIN_TIMEOUT,
        }
    }
}

/// What the reader runs on: the queue of its pipes and timers, and the factory
/// of the drainers of the JSON stream.
#[derive(Clone)]
pub struct ReaderContext {
    pub queue: TaskQueue,
    pub drainers: Rc<dyn DataPipeDrainerFactory>,
}

/// Bridges a stopped `TracingSessionHost::ReadBuffers()` stream through a
/// dedicated `TraceJsonExporter`. Dropping the reader cancels the export.
pub struct TraceJsonExportReader {
    state: Rc<ReaderState>,
}

impl TraceJsonExportReader {
    /// `kDefaultMaxOutputBytes`: 512 MB.
    pub const DEFAULT_MAX_OUTPUT_BYTES: usize = 512 * 1024 * 1024;
    /// `kDefaultExportTimeout`.
    pub const DEFAULT_EXPORT_TIMEOUT: TimeDelta = TimeDelta::from_minutes(5);
    /// `kDefaultPostExportDrainTimeout`.
    pub const DEFAULT_POST_EXPORT_DRAIN_TIMEOUT: TimeDelta = TimeDelta::from_secs(10);

    /// `SetExporterBinder()`: registers the process-global binder, or clears it
    /// with `None`. Safe to call from any thread.
    pub fn set_exporter_binder(binder: Option<SharedExporterBinder>) {
        *GLOBAL_EXPORTER_BINDER
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = binder;
    }

    /// `Start()`: starts reading `session_host` and exporting to legacy JSON with
    /// the process-global binder. Returns `None` if no binder is registered.
    pub fn start(
        context: &ReaderContext,
        session_host: &dyn TracingSessionHost,
        agent_label_filter: &str,
        on_data: OnDataCallback,
        on_complete: OnCompleteCallback,
    ) -> Option<Box<Self>> {
        Self::start_impl(
            context,
            session_host,
            agent_label_filter,
            None,
            on_data,
            on_complete,
            Limits::default(),
        )
    }

    /// `StartForTesting()`: as [`TraceJsonExportReader::start`], with an explicit
    /// `exporter_binder` (if `Some`) and custom safety `limits`.
    pub fn start_for_testing(
        context: &ReaderContext,
        session_host: &dyn TracingSessionHost,
        agent_label_filter: &str,
        exporter_binder: Option<ExporterBinder>,
        on_data: OnDataCallback,
        on_complete: OnCompleteCallback,
        limits: Option<Limits>,
    ) -> Option<Box<Self>> {
        Self::start_impl(
            context,
            session_host,
            agent_label_filter,
            exporter_binder,
            on_data,
            on_complete,
            limits.unwrap_or_default(),
        )
    }

    /// `StartImpl()`.
    fn start_impl(
        context: &ReaderContext,
        session_host: &dyn TracingSessionHost,
        agent_label_filter: &str,
        exporter_binder: Option<ExporterBinder>,
        on_data: OnDataCallback,
        on_complete: OnCompleteCallback,
        limits: Limits,
    ) -> Option<Box<Self>> {
        let (proto_producer, proto_consumer) = data_pipe(DATA_PIPE_CAPACITY);
        let (json_producer, json_consumer) = data_pipe(DATA_PIPE_CAPACITY);

        let (pending_remote, receiver) = pipe::<dyn TraceJsonExporter>(&context.queue);
        match exporter_binder {
            Some(binder) => binder(receiver),
            None => {
                if !bind_trace_json_exporter(receiver) {
                    return None;
                }
            }
        }
        let json_exporter = pending_remote.bind();

        let state = ReaderState::new(
            context,
            json_exporter,
            json_consumer,
            on_data,
            on_complete,
            limits,
        );

        session_host.read_buffers(proto_producer, Box::new(|| {}));

        let weak = Rc::downgrade(&state);
        let filter = agent_label_filter.to_owned();
        if let Some(remote) = state.json_exporter.borrow().as_ref() {
            remote.call(move |exporter| {
                exporter.export_json(
                    filter,
                    proto_consumer,
                    json_producer,
                    Box::new(move |success| {
                        if let Some(state) = weak.upgrade() {
                            state.on_export_complete(success);
                        }
                    }),
                );
            });
        }
        Some(Box::new(Self { state }))
    }
}

/// `BindTraceJsonExporter()`: passes `receiver` to the process-global binder.
/// Returns false, and drops `receiver`, if no binder is registered.
fn bind_trace_json_exporter(receiver: PendingReceiver<dyn TraceJsonExporter>) -> bool {
    // The lock is released before the binder runs, as in the C++.
    let binder = GLOBAL_EXPORTER_BINDER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    match binder {
        Some(binder) => {
            binder(receiver);
            true
        }
        None => false,
    }
}

/// The state of a reader. The callbacks of the pipes, the drainer and the timer
/// hold a `Weak` to it, so it is dropped with its reader.
struct ReaderState {
    me: Weak<ReaderState>,
    queue: TaskQueue,
    on_data: OnDataCallback,
    on_complete: RefCell<Option<OnCompleteCallback>>,
    limits: Limits,
    total_bytes_received: Cell<usize>,
    data_complete: Cell<bool>,
    export_complete: Cell<bool>,
    json_exporter: RefCell<Option<Remote<dyn TraceJsonExporter>>>,
    drainer: RefCell<Option<Box<dyn DataPipeDrainer>>>,
    timeout_timer: Cell<Option<TaskId>>,
}

impl ReaderState {
    /// The constructor of `TraceJsonExportReader`.
    fn new(
        context: &ReaderContext,
        json_exporter: Remote<dyn TraceJsonExporter>,
        json_consumer: DataPipeConsumer,
        on_data: OnDataCallback,
        on_complete: OnCompleteCallback,
        limits: Limits,
    ) -> Rc<Self> {
        let state = Rc::new_cyclic(|me| Self {
            me: me.clone(),
            queue: context.queue.clone(),
            on_data,
            on_complete: RefCell::new(Some(on_complete)),
            limits,
            total_bytes_received: Cell::new(0),
            data_complete: Cell::new(false),
            export_complete: Cell::new(false),
            json_exporter: RefCell::new(Some(json_exporter)),
            drainer: RefCell::new(None),
            timeout_timer: Cell::new(None),
        });

        let client: Rc<dyn DataPipeDrainerClient> = Rc::new(DrainerClient(state.me.clone()));
        let drainer = context.drainers.start(json_consumer, client);
        *state.drainer.borrow_mut() = Some(drainer);

        let weak = state.me.clone();
        if let Some(remote) = state.json_exporter.borrow().as_ref() {
            remote.set_disconnect_handler(move || {
                if let Some(state) = weak.upgrade() {
                    state.finish(false);
                }
            });
        }

        if limits.export_timeout != TimeDelta::ZERO {
            state.start_timer(limits.export_timeout);
        }
        state
    }

    /// `OneShotTimer::Start()`: runs `on_timeout` after `delay`, replacing any
    /// timer that is running.
    fn start_timer(&self, delay: TimeDelta) {
        self.stop_timer();
        let weak = self.me.clone();
        let id = self.queue.post_delayed(delay, move || {
            if let Some(state) = weak.upgrade() {
                state.timeout_timer.set(None);
                state.on_timeout();
            }
        });
        self.timeout_timer.set(Some(id));
    }

    /// `OneShotTimer::Stop()`.
    fn stop_timer(&self) {
        if let Some(id) = self.timeout_timer.take() {
            self.queue.cancel(id);
        }
    }

    /// Stops the timer, and releases the exporter and the drainer. The drainer
    /// is dropped outside its borrow.
    fn cancel(&self) {
        self.stop_timer();
        drop(self.json_exporter.take());
        drop(self.drainer.take());
    }

    /// `OnDataAvailable()`.
    fn on_data_available(&self, data: &[u8]) {
        let total = self.total_bytes_received.get();
        if data.len() > self.limits.max_output_bytes.saturating_sub(total) {
            self.finish(false);
            return;
        }
        self.total_bytes_received
            .set(total.saturating_add(data.len()));
        (self.on_data)(data);
    }

    /// `OnDataComplete()`.
    fn on_data_complete(&self) {
        // The drainer is dropped outside the borrow.
        drop(self.drainer.take());
        self.data_complete.set(true);
        if self.export_complete.get() {
            self.finish(true);
        }
    }

    /// `OnExportComplete()`.
    fn on_export_complete(&self, success: bool) {
        if !success {
            // Abort at once, so that no more bytes are drained from a failed or
            // compromised exporter.
            self.finish(false);
            return;
        }

        self.export_complete.set(true);
        // Release the exporter now, so that its process can exit while the
        // buffered bytes drain.
        drop(self.json_exporter.take());
        if self.data_complete.get() {
            self.finish(true);
            return;
        }

        if self.limits.post_export_drain_timeout != TimeDelta::ZERO {
            self.start_timer(self.limits.post_export_drain_timeout);
        } else {
            self.stop_timer();
        }
    }

    /// `OnTimeout()`.
    fn on_timeout(&self) {
        self.finish(false);
    }

    /// `Finish()`: stops the timer, releases the exporter and the drainer, and
    /// runs `on_complete` once.
    fn finish(&self, success: bool) {
        self.cancel();
        // Taken out first: running it may drop the reader.
        let on_complete = self.on_complete.take();
        if let Some(on_complete) = on_complete {
            on_complete(success);
        }
    }
}

impl Drop for TraceJsonExportReader {
    /// Cancels the export: the timer is stopped, and the exporter and the
    /// drainer are released.
    fn drop(&mut self) {
        self.state.cancel();
    }
}

/// The `mojo::DataPipeDrainer::Client` of a reader.
struct DrainerClient(Weak<ReaderState>);

impl DataPipeDrainerClient for DrainerClient {
    fn on_data_available(&self, data: &[u8]) {
        if let Some(state) = self.0.upgrade() {
            state.on_data_available(data);
        }
    }

    fn on_data_complete(&self) {
        if let Some(state) = self.0.upgrade() {
            state.on_data_complete();
        }
    }
}

#[cfg(test)]
mod tests;
