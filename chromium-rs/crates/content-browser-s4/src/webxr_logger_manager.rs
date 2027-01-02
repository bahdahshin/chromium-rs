// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/xr/webxr_internals/webxr_logger_manager.{h,cc}`.
//!
//! The manager keeps the session records, so that a listener that subscribes
//! later receives them, and sends each new record to every subscribed
//! listener. It also receives frame data and console messages from the
//! renderer, through a pipe.
//!
//! The generated mojom types of the WebXR internals and of `device::mojom` are
//! not in any crate. They stand here as the associated types of
//! [`WebXrRecords`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingRemote, Receiver, RemoteSet};

/// The payload types of the WebXR internals messages.
pub trait WebXrRecords: 'static {
    /// `webxr::mojom::SessionRequestedRecord`.
    type SessionRequestedRecord: Clone + 'static;
    /// `webxr::mojom::SessionRejectedRecord`.
    type SessionRejectedRecord: Clone + 'static;
    /// `webxr::mojom::SessionStartedRecord`.
    type SessionStartedRecord: Clone + 'static;
    /// `webxr::mojom::SessionStoppedRecord`.
    type SessionStoppedRecord: Clone + 'static;
    /// `webxr::mojom::RuntimeInfo`.
    type RuntimeInfo: Clone + 'static;
    /// `device::mojom::XRDeviceId`.
    type DeviceId: Clone + 'static;
    /// `device::mojom::XrFrameStatistics`.
    type FrameStatistics: Clone + 'static;
    /// `device::mojom::XrLogMessage`.
    type LogMessage: Clone + 'static;
}

/// `webxr::mojom::XRInternalsSessionListener`: a listener that the WebXR
/// internals page subscribes.
pub trait XRInternalsSessionListener<X: WebXrRecords> {
    /// `LogXrSessionRequested`.
    fn log_xr_session_requested(&self, record: X::SessionRequestedRecord);
    /// `LogXrSessionRejected`.
    fn log_xr_session_rejected(&self, record: X::SessionRejectedRecord);
    /// `LogXrSessionStarted`.
    fn log_xr_session_started(&self, record: X::SessionStartedRecord);
    /// `LogXrSessionStopped`.
    fn log_xr_session_stopped(&self, record: X::SessionStoppedRecord);
    /// `LogXrRuntimeAdded`.
    fn log_xr_runtime_added(&self, record: X::RuntimeInfo);
    /// `LogXrRuntimeRemoved`.
    fn log_xr_runtime_removed(&self, device_id: X::DeviceId);
    /// `LogFrameData`.
    fn log_frame_data(&self, statistics: X::FrameStatistics);
    /// `LogConsoleMessages`.
    fn log_console_messages(&self, message: X::LogMessage);
}

/// `device::mojom::WebXrInternalsRendererListener`: the renderer sends frame
/// data and console messages through it.
pub trait WebXrInternalsRendererListener<X: WebXrRecords> {
    /// `OnFrameData`.
    fn on_frame_data(&self, statistics: X::FrameStatistics);
    /// `OnConsoleLog`.
    fn on_console_log(&self, message: X::LogMessage);
}

/// Receives the renderer messages, and passes them to the manager. It holds a
/// `Weak` reference, so that the receiver does not keep the manager alive.
struct RendererListenerTarget<X: WebXrRecords> {
    manager: Weak<WebXrLoggerManager<X>>,
}

impl<X: WebXrRecords> WebXrInternalsRendererListener<X> for RendererListenerTarget<X> {
    fn on_frame_data(&self, statistics: X::FrameStatistics) {
        if let Some(manager) = self.manager.upgrade() {
            manager.on_frame_data(statistics);
        }
    }

    fn on_console_log(&self, message: X::LogMessage) {
        if let Some(manager) = self.manager.upgrade() {
            manager.on_console_log(message);
        }
    }
}

/// `content::WebXrLoggerManager`.
///
/// The C++ constructor takes no arguments. Here the manager needs the task
/// queue of its pipes, and it is kept in an `Rc`, so that
/// [`WebXrLoggerManager::bind_render_listener`] can point the receiver back at
/// it.
pub struct WebXrLoggerManager<X: WebXrRecords> {
    queue: TaskQueue,
    session_requested_records: RefCell<Vec<X::SessionRequestedRecord>>,
    session_rejected_records: RefCell<Vec<X::SessionRejectedRecord>>,
    session_started_records: RefCell<Vec<X::SessionStartedRecord>>,
    session_stopped_records: RefCell<Vec<X::SessionStoppedRecord>>,
    remote_set: RemoteSet<dyn XRInternalsSessionListener<X>>,
    renderer_listener_receiver: RefCell<Option<Receiver<dyn WebXrInternalsRendererListener<X>>>>,
}

impl<X: WebXrRecords> WebXrLoggerManager<X> {
    /// Creates a manager with no records and no listeners.
    pub fn new(queue: TaskQueue) -> Rc<Self> {
        Rc::new(Self {
            queue,
            session_requested_records: RefCell::default(),
            session_rejected_records: RefCell::default(),
            session_started_records: RefCell::default(),
            session_stopped_records: RefCell::default(),
            remote_set: RemoteSet::default(),
            renderer_listener_receiver: RefCell::new(None),
        })
    }

    /// `RecordSessionRequested`: sends the record to every listener, then keeps it.
    pub fn record_session_requested(&self, record: X::SessionRequestedRecord) {
        let to_send = record.clone();
        self.remote_set.call_all(move |listener| {
            listener.log_xr_session_requested(to_send.clone());
        });
        self.session_requested_records.borrow_mut().push(record);
    }

    /// `RecordSessionRejected`: sends the record to every listener, then keeps it.
    pub fn record_session_rejected(&self, record: X::SessionRejectedRecord) {
        let to_send = record.clone();
        self.remote_set.call_all(move |listener| {
            listener.log_xr_session_rejected(to_send.clone());
        });
        self.session_rejected_records.borrow_mut().push(record);
    }

    /// `RecordSessionStarted`: sends the record to every listener, then keeps it.
    pub fn record_session_started(&self, record: X::SessionStartedRecord) {
        let to_send = record.clone();
        self.remote_set.call_all(move |listener| {
            listener.log_xr_session_started(to_send.clone());
        });
        self.session_started_records.borrow_mut().push(record);
    }

    /// `RecordSessionStopped`: sends the record to every listener, keeps it,
    /// and closes the renderer listener pipe.
    pub fn record_session_stopped(&self, record: X::SessionStoppedRecord) {
        let to_send = record.clone();
        self.remote_set.call_all(move |listener| {
            listener.log_xr_session_stopped(to_send.clone());
        });
        self.session_stopped_records.borrow_mut().push(record);

        // The receiver is taken out and dropped after the borrow ends, so that
        // dropping it cannot run into a borrow of this manager.
        let receiver = self.renderer_listener_receiver.borrow_mut().take();
        drop(receiver);
    }

    /// `RecordRuntimeAdded`: these records are not kept.
    pub fn record_runtime_added(&self, record: X::RuntimeInfo) {
        self.remote_set.call_all(move |listener| {
            listener.log_xr_runtime_added(record.clone());
        });
    }

    /// `RecordRuntimeRemoved`: these records are not kept.
    pub fn record_runtime_removed(&self, device_id: X::DeviceId) {
        self.remote_set.call_all(move |listener| {
            listener.log_xr_runtime_removed(device_id.clone());
        });
    }

    /// `SubscribeToEvents`: sends all kept records to the new listener, in the
    /// order of the kinds (requested, rejected, started, stopped), then adds the
    /// listener to the set.
    pub fn subscribe_to_events(
        &self,
        pending_remote: PendingRemote<dyn XRInternalsSessionListener<X>>,
    ) {
        let remote = pending_remote.bind();

        for record in self.session_requested_records.borrow().iter() {
            let record = record.clone();
            remote.call(move |listener| listener.log_xr_session_requested(record));
        }
        for record in self.session_rejected_records.borrow().iter() {
            let record = record.clone();
            remote.call(move |listener| listener.log_xr_session_rejected(record));
        }
        for record in self.session_started_records.borrow().iter() {
            let record = record.clone();
            remote.call(move |listener| listener.log_xr_session_started(record));
        }
        for record in self.session_stopped_records.borrow().iter() {
            let record = record.clone();
            remote.call(move |listener| listener.log_xr_session_stopped(record));
        }

        self.remote_set.add(remote.unbind());
    }

    /// `BindRenderListener`: a new pipe whose receiver passes the renderer
    /// messages to this manager. The Rust version replaces the receiver of an
    /// earlier call, and does not check its binding state.
    pub fn bind_render_listener(
        self: &Rc<Self>,
    ) -> PendingRemote<dyn WebXrInternalsRendererListener<X>> {
        let (remote, receiver) = pipe::<dyn WebXrInternalsRendererListener<X>>(&self.queue);
        let target: Rc<dyn WebXrInternalsRendererListener<X>> = Rc::new(RendererListenerTarget {
            manager: Rc::downgrade(self),
        });
        let bound = receiver.bind(target);
        let previous = self.renderer_listener_receiver.replace(Some(bound));
        drop(previous);
        remote
    }

    /// `OnFrameData`: sends the frame data to every listener.
    pub fn on_frame_data(&self, statistics: X::FrameStatistics) {
        self.remote_set.call_all(move |listener| {
            listener.log_frame_data(statistics.clone());
        });
    }

    /// `OnConsoleLog`: sends the message to every listener.
    pub fn on_console_log(&self, message: X::LogMessage) {
        self.remote_set.call_all(move |listener| {
            listener.log_console_messages(message.clone());
        });
    }
}
