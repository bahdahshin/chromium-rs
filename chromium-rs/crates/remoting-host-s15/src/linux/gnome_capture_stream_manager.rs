// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gnome_capture_stream_manager.h` and `.cc`.
//!
//! [`GnomeCaptureStreamManager`] adds and removes PipeWire streams for the
//! monitors of GNOME, through the Mutter ScreenCast D-Bus API, and associates
//! each new stream with a screen ID. The class is a `CaptureStreamManager`.
//!
//! The C++ class calls D-Bus asynchronously and its callbacks keep a
//! `WeakPtr` to it. Here the state is in an `Rc<Inner>`, and the callbacks keep
//! a `Weak<Inner>`. The methods of [`Inner`] take `&self`, and the state is in
//! a `RefCell` that is never borrowed while a callback, an observer or a D-Bus
//! call runs.
//!
//! The stream is a [`PipewireCaptureStream`]. The C++ class creates the
//! default one, which is not ported, so [`GnomeCaptureStreamManager::new`]
//! takes a factory for the webrtc screen-cast stream instead.
//!
//! See the crate documentation for the differences from the C++.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use remoting_base_s1::loggable::Loggable;
use remoting_host_s1::base::screen_resolution::ScreenResolution;
use remoting_host_s1::webrtc_types::{DesktopSize, ScreenId};
use remoting_host_s13::linux::gnome_display_config_monitor::{
    Callback as MonitorCallback, Subscription as MonitorSubscription, WeakGnomeDisplayConfigMonitor,
};
use remoting_host_s2::linux::capture_stream_manager::{
    AddStreamCallback, AddStreamResult, CaptureStreamManager, Observer, Subscription,
};
use remoting_host_s3::linux::gvariant_type::Type;
use remoting_host_s4::linux::gvariant_ref::{Boxed, GVariantRef, ObjectPath, ObjectPathCStr};
use remoting_host_s5::linux::capture_stream::{CaptureStream, INVALID_PIPEWIRE_FD};
use remoting_host_s5::linux::dbus_interfaces::org_gnome_mutter_screen_cast as mutter;
use remoting_host_s5::linux::gnome_display_config::GnomeDisplayConfig;
use remoting_host_s8::pipewire_capture_stream::{
    FrameRateChangeCallback, FrameRateUpdateMode, PipewireCaptureStream, ScreenCastStream,
};
use remoting_host_s9::linux::gdbus_connection_ref::{
    CallCallback, CallOptions, GDBusConnectionRef, MethodSpec, PropertySpec, SignalCallback,
    SignalSpec, SignalSubscription,
};

/// `kScreenCastBusName`.
const SCREEN_CAST_BUS_NAME: &str = "org.gnome.Mutter.ScreenCast";

/// `kCursorModeMetadata`: include the cursor in the PipeWire stream metadata.
const CURSOR_MODE_METADATA: u32 = 2;

/// The stream that the manager holds. The stream is shared, so that a
/// `Weak` to it can be given out, and it is mutable.
type Stream = RefCell<PipewireCaptureStream>;

/// `Mutter ScreenCast.Session.RecordVirtual()`.
struct RecordVirtualSpec;

impl MethodSpec for RecordVirtualSpec {
    const INTERFACE_NAME: &'static str = mutter::session::RecordVirtual::INTERFACE_NAME;
    const METHOD_NAME: &'static str = mutter::session::RecordVirtual::METHOD_NAME;
    const IN_TYPE: &'static str = mutter::session::RecordVirtual::IN_TYPE;
    const OUT_TYPE: &'static str = mutter::session::RecordVirtual::OUT_TYPE;
}

/// `Mutter ScreenCast.Session.RecordMonitor()`.
struct RecordMonitorSpec;

impl MethodSpec for RecordMonitorSpec {
    const INTERFACE_NAME: &'static str = mutter::session::RecordMonitor::INTERFACE_NAME;
    const METHOD_NAME: &'static str = mutter::session::RecordMonitor::METHOD_NAME;
    const IN_TYPE: &'static str = mutter::session::RecordMonitor::IN_TYPE;
    const OUT_TYPE: &'static str = mutter::session::RecordMonitor::OUT_TYPE;
}

/// `Mutter ScreenCast.Stream.Start()`.
struct StreamStartSpec;

impl MethodSpec for StreamStartSpec {
    const INTERFACE_NAME: &'static str = mutter::stream::Start::INTERFACE_NAME;
    const METHOD_NAME: &'static str = mutter::stream::Start::METHOD_NAME;
    const IN_TYPE: &'static str = mutter::stream::Start::IN_TYPE;
    const OUT_TYPE: &'static str = mutter::stream::Start::OUT_TYPE;
}

/// `Mutter ScreenCast.Stream.Stop()`.
struct StreamStopSpec;

impl MethodSpec for StreamStopSpec {
    const INTERFACE_NAME: &'static str = mutter::stream::Stop::INTERFACE_NAME;
    const METHOD_NAME: &'static str = mutter::stream::Stop::METHOD_NAME;
    const IN_TYPE: &'static str = mutter::stream::Stop::IN_TYPE;
    const OUT_TYPE: &'static str = mutter::stream::Stop::OUT_TYPE;
}

/// `Mutter ScreenCast.Stream.Parameters`.
struct StreamParametersSpec;

impl PropertySpec for StreamParametersSpec {
    const INTERFACE_NAME: &'static str = mutter::stream::Parameters::INTERFACE_NAME;
    const PROPERTY_NAME: &'static str = mutter::stream::Parameters::PROPERTY_NAME;
    const TYPE: &'static str = mutter::stream::Parameters::TYPE;
    const READABLE: bool = mutter::stream::Parameters::READABLE;
    const WRITABLE: bool = mutter::stream::Parameters::WRITABLE;
}

/// `Mutter ScreenCast.Stream.PipeWireStreamAdded`.
struct PipeWireStreamAddedSpec;

impl SignalSpec for PipeWireStreamAddedSpec {
    const INTERFACE_NAME: &'static str = mutter::stream::PipeWireStreamAdded::INTERFACE_NAME;
    const SIGNAL_NAME: &'static str = mutter::stream::PipeWireStreamAdded::SIGNAL_NAME;
    const TYPE: &'static str = mutter::stream::PipeWireStreamAdded::TYPE;
}

/// What a request adds. In C++ these are two optionals, and exactly one of
/// them is set.
#[derive(Clone, Debug)]
enum StreamRequestKind {
    /// `AddStreamRequest::VirtualStreamInfo`: the Mutter `RecordVirtual()` call
    /// creates the virtual monitor.
    Virtual {
        initial_resolution: ScreenResolution,
    },
    /// `AddStreamRequest::MonitorStreamInfo`: the Mutter `RecordMonitor()` call
    /// records a monitor that exists already.
    Monitor { connector: String },
}

/// `AddStreamRequest`.
struct AddStreamRequest {
    kind: StreamRequestKind,
    /// Called after the stream is added to the active streams list and is ready
    /// to be used.
    callback: AddStreamCallback<Stream>,
}

/// `StreamInfo`.
struct StreamInfo {
    stream: Rc<Stream>,
    stream_path: ObjectPath,
    is_virtual_stream: bool,
    is_deleting: bool,
}

/// The members of the manager that change. `connection_` and the others that
/// `Init()` sets are here too.
#[derive(Default)]
struct State {
    /// `connection_`. Default-constructed until `init()` is called.
    connection: GDBusConnectionRef,
    screencast_session_path: ObjectPath,
    on_frame_rate_change: Option<FrameRateChangeCallback>,
    /// `monitors_changed_subscription_`.
    monitors_changed_subscription: Option<MonitorSubscription>,
    /// `last_seen_display_config_`: `None` until the initial config is loaded.
    last_seen_display_config: Option<GnomeDisplayConfig>,
    /// screen ID => stream.
    streams: BTreeMap<ScreenId, StreamInfo>,
    /// Requests are served one at a time, in order. This is crucial to ensure
    /// that a stream is associated with the correct screen ID.
    pending_add_stream_requests: VecDeque<AddStreamRequest>,
    /// The stream that is being created. It is set only during stream creation,
    /// then it moves to `streams`, or it is reset after a failure.
    pending_stream: Option<Rc<Stream>>,
    pending_stream_path: ObjectPath,
    pending_stream_added_signal: Option<Box<SignalSubscription>>,
}

/// The shared part of the manager, which the callbacks reach through a `Weak`.
struct Inner {
    /// `weak_ptr_factory_`: the weak pointer to this object.
    self_weak: Weak<Inner>,
    /// The sequence of the stream. The stream posts its tasks to it.
    queue: TaskQueue,
    /// Makes the webrtc screen-cast stream of each new PipeWire stream. The C++
    /// `DefaultScreenCastStream` is not ported, so the caller supplies it.
    stream_factory: Box<dyn Fn() -> Box<dyn ScreenCastStream>>,
    state: RefCell<State>,
    observers: ObserverList<dyn Observer<Stream>>,
}

/// A class that allows for adding and removing a PipeWire stream, and
/// associating it with the screen ID.
///
/// The screen ID is computed from the connector name of the virtual display.
/// While mutter internally knows the connector name of the PipeWire stream, it
/// is not included in any of the results of the `org.gnome.Mutter.ScreenCast`
/// D-Bus API. There is a mutter bug to make it happen:
/// <https://gitlab.gnome.org/GNOME/mutter/-/issues/3812>.
///
/// For now, this class just watches for changes of the display config and tries
/// to associate a newly created stream with a monitor that it has not seen
/// before. It tries to create streams one at a time, which minimizes the
/// possibility of race conditions, but virtual or physical monitors that are
/// not managed by this class could still cause issues if they are added during
/// stream creation.
pub struct GnomeCaptureStreamManager {
    inner: Rc<Inner>,
}

/// A weak pointer to a [`GnomeCaptureStreamManager`]: `GetWeakPtr()`.
#[derive(Clone)]
pub struct WeakGnomeCaptureStreamManager {
    inner: Weak<Inner>,
}

impl WeakGnomeCaptureStreamManager {
    /// Returns the manager if it still exists.
    pub fn upgrade(&self) -> Option<GnomeCaptureStreamManager> {
        self.inner
            .upgrade()
            .map(|inner| GnomeCaptureStreamManager { inner })
    }
}

/// Makes the `a{sv}` value of `entries`, as the `std::array` of pairs of the C++
/// call arguments.
fn variant_dict(entries: Vec<(&str, GVariantRef)>) -> Result<GVariantRef, Loggable> {
    let mut children = Vec::with_capacity(entries.len());
    for (key, value) in entries {
        let key = GVariantRef::from_value(&key)?;
        children.push(GVariantRef::new_dict_entry(key, value)?);
    }
    GVariantRef::new_array(&Type::new("{sv}"), children)
}

/// The `cursor-mode` option, as a variant. `GVariantFrom(Boxed{...})` in C++.
fn cursor_mode_option() -> Result<GVariantRef, Loggable> {
    GVariantRef::from_value(&Boxed {
        value: CURSOR_MODE_METADATA,
    })
}

/// The arguments of `RecordVirtual()`: `(a{sv})`.
fn record_virtual_arguments() -> Result<GVariantRef, Loggable> {
    let options = variant_dict(vec![
        ("cursor-mode", cursor_mode_option()?),
        (
            "is-platform",
            GVariantRef::from_value(&Boxed { value: true })?,
        ),
    ])?;
    Ok(GVariantRef::new_tuple(vec![options]))
}

/// The arguments of `RecordMonitor(connector, options)`: `(sa{sv})`.
fn record_monitor_arguments(connector: &str) -> Result<GVariantRef, Loggable> {
    let options = variant_dict(vec![("cursor-mode", cursor_mode_option()?)])?;
    Ok(GVariantRef::new_tuple(vec![
        GVariantRef::from_value(&connector)?,
        options,
    ]))
}

impl Inner {
    fn weak(&self) -> Weak<Inner> {
        self.self_weak.clone()
    }

    /// `CheckAddStreamResultAndContinue()`: the callback of a call. On success
    /// it calls `success`, and on failure it reports `error_context` with the
    /// error. It does nothing if the manager is gone.
    fn check_add_stream_result_and_continue<T: 'static>(
        &self,
        success: fn(&Inner, T),
        error_context: &'static str,
    ) -> CallCallback<T> {
        let weak = self.weak();
        Box::new(move |result: Result<T, Loggable>| {
            let Some(that) = weak.upgrade() else {
                return;
            };
            match result {
                Ok(value) => success(&that, value),
                Err(error) => that.on_add_stream_error(error_context, error),
            }
        })
    }

    /// `MaybeAddStreamForCurrentRequest()`: adds a stream for the request at the
    /// front of the queue, if there is one.
    fn maybe_add_stream_for_current_request(&self) {
        let (connection, session_path, kind, on_frame_rate_change) = {
            let st = self.state.borrow();
            let Some(current) = st.pending_add_stream_requests.front() else {
                return;
            };
            (
                st.connection.clone(),
                st.screencast_session_path.clone(),
                current.kind.clone(),
                st.on_frame_rate_change.clone(),
            )
        };

        let (frame_rate_mode, change_callback) = match kind {
            StreamRequestKind::Virtual { .. } => {
                (FrameRateUpdateMode::ResolutionBounce, on_frame_rate_change)
            }
            StreamRequestKind::Monitor { .. } => (FrameRateUpdateMode::InPlace, None),
        };
        // Mutter does not apply a virtual monitor maxFramerate update without a
        // mode change, so the virtual stream bounces its resolution.
        let stream = PipewireCaptureStream::new(
            self.queue.clone(),
            (self.stream_factory)(),
            frame_rate_mode,
            change_callback,
        );
        self.state.borrow_mut().pending_stream = Some(Rc::new(RefCell::new(stream)));

        let session_path = ObjectPathCStr::from(&session_path);
        match kind {
            StreamRequestKind::Virtual { .. } => {
                // Add virtual stream.
                match record_virtual_arguments() {
                    Ok(arguments) => connection
                        .call_method::<RecordVirtualSpec, GVariantRef, (ObjectPath,)>(
                            Some(SCREEN_CAST_BUS_NAME),
                            session_path,
                            &arguments,
                            self.check_add_stream_result_and_continue(
                                Inner::on_stream_created,
                                "Failed to create and record virtual monitor",
                            ),
                            CallOptions::default(),
                        ),
                    Err(error) => self
                        .on_add_stream_error("Failed to create and record virtual monitor", error),
                }
            }
            StreamRequestKind::Monitor { connector } => {
                // Add monitor stream.
                match record_monitor_arguments(&connector) {
                    Ok(arguments) => connection
                        .call_method::<RecordMonitorSpec, GVariantRef, (ObjectPath,)>(
                            Some(SCREEN_CAST_BUS_NAME),
                            session_path,
                            &arguments,
                            self.check_add_stream_result_and_continue(
                                Inner::on_stream_created,
                                "Failed to record monitor",
                            ),
                            CallOptions::default(),
                        ),
                    Err(error) => self.on_add_stream_error("Failed to record monitor", error),
                }
            }
        }
    }

    /// `MaybeAddMonitorStreams()`: queues a monitor stream for each monitor in
    /// the last config that has no stream and no pending request.
    fn maybe_add_monitor_streams(&self) {
        {
            let mut st = self.state.borrow_mut();
            let connectors: Vec<String> = match &st.last_seen_display_config {
                Some(config) => config.monitors.keys().cloned().collect(),
                None => {
                    debug_assert!(false, "the display config is loaded");
                    return;
                }
            };
            for connector in connectors {
                // Only add a monitor stream if it is not in `streams` and not
                // already in the add stream request queue.
                let is_pending = st.pending_add_stream_requests.iter().any(|request| {
                    matches!(&request.kind, StreamRequestKind::Monitor { connector: pending } if *pending == connector)
                });
                let has_stream = st
                    .streams
                    .contains_key(&GnomeDisplayConfig::get_screen_id(&connector));
                if !is_pending && !has_stream {
                    // HOST_LOG is left out. The C++ callback logs an error if the
                    // stream cannot be added, which is also left out.
                    st.pending_add_stream_requests.push_back(AddStreamRequest {
                        kind: StreamRequestKind::Monitor { connector },
                        callback: Box::new(|_result| {}),
                    });
                }
            }
        }
        let should_add = {
            let st = self.state.borrow();
            !st.pending_add_stream_requests.is_empty() && st.pending_stream.is_none()
        };
        if should_add {
            self.maybe_add_stream_for_current_request();
        }
    }

    /// `RemoveInvalidStreams()`: removes the streams whose monitor is no longer
    /// in the last config, and that are not being deleted.
    fn remove_invalid_streams(&self) {
        let unseen: Vec<ScreenId> = {
            let st = self.state.borrow();
            let Some(config) = st.last_seen_display_config.as_ref() else {
                debug_assert!(false, "the display config is loaded");
                return;
            };
            let mut unseen: BTreeSet<ScreenId> = st
                .streams
                .iter()
                .filter(|(_, info)| !info.is_deleting)
                .map(|(screen_id, _)| *screen_id)
                .collect();
            for connector in config.monitors.keys() {
                unseen.remove(&GnomeDisplayConfig::get_screen_id(connector));
            }
            unseen.into_iter().collect()
        };
        for screen_id in unseen {
            // HOST_LOG is left out.
            self.remove_stream(screen_id, /* can_remove_monitor_stream= */ true);
        }
    }

    /// `RemoveStream()`: calls Stop() on the stream of `screen_id`.
    fn remove_stream(&self, screen_id: ScreenId, can_remove_monitor_stream: bool) {
        let (connection, stream_path) = {
            let mut st = self.state.borrow_mut();
            let connection = st.connection.clone();
            let Some(info) = st.streams.get_mut(&screen_id) else {
                // The C++ logs an error here.
                return;
            };
            if !can_remove_monitor_stream && !info.is_virtual_stream {
                // The C++ logs an error here.
                return;
            }
            if info.is_deleting {
                // The C++ logs at verbose level here.
                return;
            }
            // The virtual monitor will not be removed until the screencast Stop()
            // method is called.
            info.is_deleting = true;
            (connection, info.stream_path.clone())
        };
        let weak = self.weak();
        connection.call_method::<StreamStopSpec, (), ()>(
            Some(SCREEN_CAST_BUS_NAME),
            ObjectPathCStr::from(&stream_path),
            &(),
            Box::new(move |result: Result<(), Loggable>| {
                if let Some(that) = weak.upgrade() {
                    that.on_stream_stopped(screen_id, result);
                }
            }),
            CallOptions::default(),
        );
    }

    /// `RunCurrentAddStreamCallback()`: runs the callback of the front request
    /// and removes it. Then it adds the next stream, if there is one.
    fn run_current_add_stream_callback(&self, result: AddStreamResult<Stream>) {
        let (dropped_pending_stream, callback) = {
            let mut st = self.state.borrow_mut();
            let dropped = st.pending_stream.take();
            let request = st.pending_add_stream_requests.pop_front();
            debug_assert!(request.is_some(), "a request is pending");
            (dropped, request.map(|request| request.callback))
        };
        drop(dropped_pending_stream);
        let stream = result.as_ref().ok().cloned();
        if let Some(callback) = callback {
            callback(result);
        }
        if let Some(stream) = stream {
            self.observers
                .notify(|observer| observer.on_pipewire_capture_stream_added(stream.clone()));
        }
        self.maybe_add_stream_for_current_request();
    }

    /// `OnAddStreamError()`.
    fn on_add_stream_error(&self, error_message: &str, error_context: Loggable) {
        self.run_current_add_stream_callback(Err(format!(
            "{error_message}: {}",
            error_context.to_log_string()
        )));
    }

    /// `OnStreamCreated()`: the reply of `RecordVirtual()` or `RecordMonitor()`.
    /// It reads the parameters of the stream.
    fn on_stream_created(&self, args: (ObjectPath,)) {
        // HOST_LOG is left out.
        let (connection, stream_path) = {
            let mut st = self.state.borrow_mut();
            st.pending_stream_path = args.0;
            (st.connection.clone(), st.pending_stream_path.clone())
        };
        connection.get_property_spec::<StreamParametersSpec, GVariantRef>(
            Some(SCREEN_CAST_BUS_NAME),
            ObjectPathCStr::from(&stream_path),
            self.check_add_stream_result_and_continue(
                Inner::on_stream_parameters,
                "Failed to retrieve stream parameters",
            ),
            CallOptions::default(),
        );
    }

    /// `OnStreamParameters()`: reads the `mapping-id` of the stream, subscribes
    /// to its PipeWire stream added signal, then starts the stream.
    fn on_stream_parameters(&self, parameters: GVariantRef) {
        // HOST_LOG of the parameters is left out.
        let Some(mapping_value) = parameters.look_up(&"mapping-id") else {
            self.run_current_add_stream_callback(Err(
                "mapping-id stream parameter not present".to_string()
            ));
            return;
        };
        let mapping_id = match mapping_value.into_value::<Boxed<String>>() {
            Ok(boxed) => boxed.value,
            Err(error) => {
                self.run_current_add_stream_callback(Err(format!(
                    " Failed to retrieve mapping-id stream parameter: {}",
                    error.to_log_string()
                )));
                return;
            }
        };

        // Note that both OnStreamStarted and OnPipeWireStreamAdded may invoke
        // the AddStreamCallback, but the former only does so on error and the
        // latter unsubscribes from the signal, meaning that it is guaranteed
        // only to be called once per stream.
        let (connection, stream_path) = {
            let st = self.state.borrow();
            (st.connection.clone(), st.pending_stream_path.clone())
        };
        let weak = self.weak();
        let on_added: SignalCallback<(u32,)> = Rc::new(move |args: (u32,)| {
            if let Some(that) = weak.upgrade() {
                that.on_pipewire_stream_added(mapping_id.clone(), args);
            }
        });
        let subscription = connection.signal_subscribe_spec::<PipeWireStreamAddedSpec, (u32,)>(
            Some(SCREEN_CAST_BUS_NAME),
            Some(ObjectPathCStr::from(&stream_path)),
            on_added,
        );
        let old_subscription = self
            .state
            .borrow_mut()
            .pending_stream_added_signal
            .replace(subscription);
        drop(old_subscription);

        connection.call_method::<StreamStartSpec, (), ()>(
            Some(SCREEN_CAST_BUS_NAME),
            ObjectPathCStr::from(&stream_path),
            &(),
            self.check_add_stream_result_and_continue(
                Inner::on_stream_started,
                "Failed to start monitor stream",
            ),
            CallOptions::default(),
        );
    }

    /// `OnStreamStarted()`. It does nothing: the manager still waits for the
    /// PipeWire stream added signal.
    fn on_stream_started(&self, _args: ()) {}

    /// `OnStreamStopped()`: the reply of `Stop()`. On success the stream is
    /// removed and its observers are told.
    fn on_stream_stopped(&self, screen_id: ScreenId, result: Result<(), Loggable>) {
        if result.is_err() {
            // The C++ logs an error and clears `is_deleting`. The port does not
            // create an entry for a screen ID that has no stream, which the C++
            // `operator[]` would do with an empty stream.
            // The log is left out.
            let mut st = self.state.borrow_mut();
            if let Some(info) = st.streams.get_mut(&screen_id) {
                info.is_deleting = false;
            }
            return;
        }
        let removed = self.state.borrow_mut().streams.remove(&screen_id);
        if removed.is_some() {
            drop(removed);
            self.observers
                .notify(|observer| observer.on_pipewire_capture_stream_removed(screen_id));
        }
    }

    /// `OnPipeWireStreamAdded()`: the signal that gives the PipeWire node of the
    /// pending stream. It starts the video capture, then associates the stream
    /// with its screen ID if it is a monitor stream.
    fn on_pipewire_stream_added(&self, mapping_id: String, args: (u32,)) {
        // Ensure method is only run this once per stream.
        let old_subscription = self.state.borrow_mut().pending_stream_added_signal.take();
        drop(old_subscription);

        let (pending_stream, kind) = {
            let st = self.state.borrow();
            let Some(pending_stream) = st.pending_stream.clone() else {
                debug_assert!(false, "a stream is pending");
                return;
            };
            let Some(current) = st.pending_add_stream_requests.front() else {
                debug_assert!(false, "a request is pending");
                return;
            };
            (pending_stream, current.kind.clone())
        };

        let node_id = args.0;
        match &kind {
            StreamRequestKind::Virtual { initial_resolution } => {
                pending_stream.borrow_mut().set_pipewire_stream(
                    node_id,
                    *initial_resolution.dimensions(),
                    &mapping_id,
                    INVALID_PIPEWIRE_FD,
                );
            }
            StreamRequestKind::Monitor { .. } => {
                pending_stream.borrow_mut().set_pipewire_stream(
                    node_id,
                    DesktopSize::default(),
                    &mapping_id,
                    INVALID_PIPEWIRE_FD,
                );
            }
        }
        // Start capturing now, which creates the virtual monitor (if applicable)
        // and allows the video capturer to be created.
        pending_stream.borrow_mut().start_video_capture();

        if let StreamRequestKind::Monitor { connector } = kind {
            self.associate_pending_stream(GnomeDisplayConfig::get_screen_id(&connector));
        }
    }

    /// `OnGnomeDisplayConfigChanged()`: the display config of GNOME changed.
    fn on_gnome_display_config_changed(&self, config: &GnomeDisplayConfig) {
        // See the comment in add_virtual_stream().
        let is_first_config = self.state.borrow().last_seen_display_config.is_none();
        if is_first_config {
            {
                let st = self.state.borrow();
                debug_assert!(st.pending_stream.is_none());
                debug_assert!(st.streams.is_empty());
            }
            self.state.borrow_mut().last_seen_display_config = Some(config.clone());
            self.maybe_add_monitor_streams();
            let should_add_virtual = {
                let st = self.state.borrow();
                !st.pending_add_stream_requests.is_empty() && st.pending_stream.is_none()
            };
            if should_add_virtual {
                // HOST_LOG is left out.
                self.maybe_add_stream_for_current_request();
            }
            self.set_use_damage_region();
            return;
        }

        // Early-return if we are not in the process of adding a virtual stream.
        let not_adding_virtual = {
            let st = self.state.borrow();
            st.pending_stream.is_none()
                || (!st.pending_add_stream_requests.is_empty()
                    && matches!(
                        st.pending_add_stream_requests
                            .front()
                            .map(|request| &request.kind),
                        Some(StreamRequestKind::Monitor { .. })
                    ))
        };
        if not_adding_virtual {
            self.state.borrow_mut().last_seen_display_config = Some(config.clone());
            self.maybe_add_monitor_streams();
            self.remove_invalid_streams();
            self.set_use_damage_region();
            return;
        }

        // Find the new virtual monitor and associate it with the pending virtual
        // stream. The monitor streams are not added here, since that would create
        // a monitor stream for the newly created virtual monitor. This, however,
        // means if a new physical or virtual monitor is created externally, it
        // will cause a race condition and the virtual stream could be associated
        // with the wrong monitor.
        let previous_config = self
            .state
            .borrow_mut()
            .last_seen_display_config
            .replace(config.clone())
            .unwrap_or_default();

        self.remove_invalid_streams();

        let mut new_screen_ids: Vec<ScreenId> = {
            let st = self.state.borrow();
            let Some(current) = st.last_seen_display_config.as_ref() else {
                debug_assert!(false, "the display config is loaded");
                return;
            };
            current
                .monitors
                .keys()
                .filter(|name| !previous_config.monitors.contains_key(*name))
                .map(|name| GnomeDisplayConfig::get_screen_id(name))
                .collect()
        };
        if new_screen_ids.is_empty() {
            // The C++ logs a warning here.
            return;
        }
        if new_screen_ids.len() > 1 {
            // The C++ logs a warning here. The lowest screen ID is chosen, which
            // is the first after sorting.
            new_screen_ids.sort();
        }
        if let Some(first) = new_screen_ids.first() {
            self.associate_pending_stream(*first);
        }
    }

    /// `AssociatePendingStream()`: moves the pending stream to `streams` under
    /// `screen_id`, then completes the request.
    fn associate_pending_stream(&self, screen_id: ScreenId) {
        let pending_stream = self.state.borrow().pending_stream.clone();
        let Some(pending_stream) = pending_stream else {
            // The C++ logs a warning here.
            return;
        };
        // HOST_LOG is left out.
        pending_stream.borrow_mut().set_screen_id(screen_id);
        let weak_stream = Rc::downgrade(&pending_stream);
        {
            let mut st = self.state.borrow_mut();
            debug_assert!(!st.streams.contains_key(&screen_id));
            let is_virtual_stream = matches!(
                st.pending_add_stream_requests
                    .front()
                    .map(|request| &request.kind),
                Some(StreamRequestKind::Virtual { .. })
            );
            let stream_path = std::mem::take(&mut st.pending_stream_path);
            // The pending stream moves to `streams`. Its other holder is the local
            // `pending_stream`, which is moved into the info below.
            st.pending_stream = None;
            st.streams.insert(
                screen_id,
                StreamInfo {
                    stream: pending_stream,
                    stream_path,
                    is_virtual_stream,
                    is_deleting: false,
                },
            );
        }
        self.set_use_damage_region();
        self.run_current_add_stream_callback(Ok(weak_stream));
    }

    /// `SetUseDamageRegion()`: sets, for each stream, whether it uses the
    /// damage region.
    fn set_use_damage_region(&self) {
        let updates: Vec<(Rc<Stream>, bool)> = {
            let st = self.state.borrow();
            let Some(config) = st.last_seen_display_config.as_ref() else {
                debug_assert!(false, "the display config is loaded");
                return;
            };
            st.streams
                .iter()
                .filter_map(|(screen_id, info)| {
                    let Some((_, monitor)) = config.find_monitor(*screen_id) else {
                        // The C++ logs an error here.
                        return None;
                    };
                    // Given mutter's bug with the reported damage region, it is only
                    // safe to enable damage region if the monitor is at the top-left
                    // corner with 100% scaling.
                    // See: https://gitlab.gnome.org/GNOME/mutter/-/issues/4269
                    // Note: This bug only seems to happen in virtual streams.
                    let use_damage_region = !info.is_virtual_stream
                        || (monitor.x == 0 && monitor.y == 0 && monitor.scale == 1.0);
                    Some((Rc::clone(&info.stream), use_damage_region))
                })
                .collect()
        };
        for (stream, use_damage_region) in updates {
            stream.borrow_mut().set_use_damage_region(use_damage_region);
        }
    }
}

impl CaptureStreamManager for GnomeCaptureStreamManager {
    type CaptureStream = Stream;

    /// `AddObserver()`. Dropping the subscription removes the observer.
    fn add_observer(&mut self, observer: Rc<dyn Observer<Stream>>) -> Subscription {
        self.inner.observers.add(&observer);
        let weak_observer = Rc::downgrade(&observer);
        let weak_inner = self.inner.weak();
        Subscription::new(Box::new(move || {
            let (Some(observer), Some(inner)) = (weak_observer.upgrade(), weak_inner.upgrade())
            else {
                return;
            };
            inner.observers.remove(&observer);
        }))
    }

    /// `GetStream()`. Returns an empty `Weak` if there is no stream.
    fn get_stream(&self, screen_id: ScreenId) -> Weak<Stream> {
        self.inner
            .state
            .borrow()
            .streams
            .get(&screen_id)
            .map(|info| Rc::downgrade(&info.stream))
            .unwrap_or_default()
    }

    /// `AddVirtualStream()`.
    fn add_virtual_stream(
        &mut self,
        initial_resolution: &ScreenResolution,
        callback: AddStreamCallback<Stream>,
    ) {
        let start_now = {
            let mut st = self.inner.state.borrow_mut();
            st.pending_add_stream_requests.push_back(AddStreamRequest {
                kind: StreamRequestKind::Virtual {
                    initial_resolution: *initial_resolution,
                },
                callback,
            });
            // We can't safely start adding the stream if we haven't received the
            // initial display config, since otherwise we wouldn't tell which
            // monitor is newly added. The C++ logs at each of the two waits, which
            // is left out.
            st.last_seen_display_config.is_some() && st.pending_add_stream_requests.len() == 1
        };
        if start_now {
            self.inner.maybe_add_stream_for_current_request();
        }
    }

    /// `RemoveVirtualStream()`.
    fn remove_virtual_stream(&mut self, screen_id: ScreenId) {
        self.inner
            .remove_stream(screen_id, /* can_remove_monitor_stream= */ false);
    }

    /// `GetActiveStreams()`.
    fn get_active_streams(&self) -> BTreeMap<ScreenId, Weak<Stream>> {
        self.inner
            .state
            .borrow()
            .streams
            .iter()
            .map(|(screen_id, info)| (*screen_id, Rc::downgrade(&info.stream)))
            .collect()
    }
}

impl GnomeCaptureStreamManager {
    /// Creates a manager. `queue` is the sequence of the streams, and
    /// `stream_factory` makes the webrtc screen-cast stream of each new stream.
    /// The C++ constructor takes no arguments, since it makes the default stream
    /// itself.
    pub fn new(
        queue: TaskQueue,
        stream_factory: Box<dyn Fn() -> Box<dyn ScreenCastStream>>,
    ) -> Self {
        let inner = Rc::new_cyclic(|self_weak| Inner {
            self_weak: self_weak.clone(),
            queue,
            stream_factory,
            state: RefCell::new(State::default()),
            observers: ObserverList::default(),
        });
        Self { inner }
    }

    /// `Init()`: sets the connection, the session and the callback of frame rate
    /// changes, and subscribes to the display config. The initial config is
    /// delivered at once, if the monitor has one. `connection` is cloned, since
    /// the port has no raw pointer to keep.
    pub fn init(
        &self,
        connection: &GDBusConnectionRef,
        display_config_monitor: WeakGnomeDisplayConfigMonitor,
        screencast_session_path: ObjectPath,
        on_frame_rate_change: Option<FrameRateChangeCallback>,
    ) {
        {
            let mut st = self.inner.state.borrow_mut();
            st.connection = connection.clone();
            st.screencast_session_path = screencast_session_path;
            st.on_frame_rate_change = on_frame_rate_change;
        }
        // The C++ stores the monitor as `display_config_monitor_`, but never
        // assigns that member, so it is not kept here.
        if let Some(monitor) = display_config_monitor.upgrade() {
            let weak = self.inner.weak();
            let callback: MonitorCallback = Rc::new(move |config: &GnomeDisplayConfig| {
                if let Some(that) = weak.upgrade() {
                    that.on_gnome_display_config_changed(config);
                }
            });
            // The callback can run before this returns, so no borrow is held.
            let subscription: MonitorSubscription = monitor.add_callback(callback, true);
            let old = self
                .inner
                .state
                .borrow_mut()
                .monitors_changed_subscription
                .replace(subscription);
            drop(old);
        }
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> WeakGnomeCaptureStreamManager {
        WeakGnomeCaptureStreamManager {
            inner: Rc::downgrade(&self.inner),
        }
    }
}
