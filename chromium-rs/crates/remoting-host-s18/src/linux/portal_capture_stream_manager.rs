// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/portal_capture_stream_manager.h` and `.cc`.
//!
//! [`PortalCaptureStreamManager`] creates the PipeWire streams of the XDG
//! desktop portal: it selects the sources of a ScreenCast session, starts the
//! RemoteDesktop session, opens the PipeWire remote and makes one stream per
//! node that the portal reports. The class is a `CaptureStreamManager`.
//!
//! The C++ class calls D-Bus asynchronously, and its callbacks keep a
//! `WeakPtr` to it. Here the state is in an `Rc<Inner>`, and the callbacks keep
//! a `Weak<Inner>`. The state is in a `RefCell` that is never borrowed while a
//! callback, an observer or a D-Bus call runs.
//!
//! The stream is a [`PipewireCaptureStream`]. The C++ class makes the default
//! one, which is not ported, so [`PortalCaptureStreamManager::new`] takes a
//! factory for the webrtc screen-cast stream instead.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::os::fd::{AsRawFd, OwnedFd};
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use remoting_base_s1::from_here;
use remoting_base_s1::loggable::Loggable;
use remoting_host_s1::base::screen_resolution::ScreenResolution;
use remoting_host_s1::webrtc_types::{DesktopSize, ScreenId};
use remoting_host_s10::linux::scoped_portal_request::ScopedPortalRequest;
use remoting_host_s2::linux::capture_stream_manager::{
    AddStreamCallback, CaptureStreamManager, Observer, Subscription,
};
use remoting_host_s3::linux::gvariant_type::Type;
use remoting_host_s4::linux::gvariant_dict_builder::GVariantDictBuilder;
use remoting_host_s4::linux::gvariant_ref::{Boxed, GVariantRef, ObjectPath, ObjectPathCStr};
use remoting_host_s5::linux::capture_stream::CaptureStream;
use remoting_host_s7::linux::dbus_interfaces::org_freedesktop_portal_remote_desktop as remote_desktop;
use remoting_host_s7::linux::dbus_interfaces::org_freedesktop_portal_screen_cast as screen_cast;
use remoting_host_s8::pipewire_capture_stream::{
    DesktopRect, FrameRateUpdateMode, PipewireCaptureStream, ScreenCastStream,
};
use remoting_host_s9::linux::gdbus_connection_ref::{
    CallCallback, CallOptions, GDBusConnectionRef, GDBusFdList, MethodSpec,
};
use remoting_host_s9::linux::portal_utils::{
    read_gvariant_dict_value, K_PORTAL_BUS_NAME, K_PORTAL_OBJECT_PATH,
};

/// The stream that the manager holds. The stream is shared, so that a `Weak`
/// to it can be given out, and it is mutable.
pub type Stream = RefCell<PipewireCaptureStream>;

/// `InitCallback`: called once with the result of [`PortalCaptureStreamManager::init`].
pub type InitCallback = Box<dyn FnOnce(Result<(), String>)>;

/// The default resolution of a stream whose size the portal does not report.
const DEFAULT_RESOLUTION: DesktopSize = DesktopSize::new(1920, 1080);

/// `kVirtual` source type of `ScreenCast.SelectSources`.
const SOURCE_TYPE_VIRTUAL: u32 = 4;
/// `kMonitor` source type of `ScreenCast.SelectSources`.
const SOURCE_TYPE_MONITOR: u32 = 1;
/// `kMetadata` cursor mode of `ScreenCast.SelectSources`.
const CURSOR_MODE_METADATA: u32 = 4;

/// `ScreenCast.SelectSources()`.
struct SelectSourcesSpec;

impl MethodSpec for SelectSourcesSpec {
    const INTERFACE_NAME: &'static str = screen_cast::SelectSources::INTERFACE_NAME;
    const METHOD_NAME: &'static str = screen_cast::SelectSources::METHOD_NAME;
    const IN_TYPE: &'static str = screen_cast::SelectSources::IN_TYPE;
    const OUT_TYPE: &'static str = screen_cast::SelectSources::OUT_TYPE;
}

/// `RemoteDesktop.Start()`.
struct StartSpec;

impl MethodSpec for StartSpec {
    const INTERFACE_NAME: &'static str = remote_desktop::Start::INTERFACE_NAME;
    const METHOD_NAME: &'static str = remote_desktop::Start::METHOD_NAME;
    const IN_TYPE: &'static str = remote_desktop::Start::IN_TYPE;
    const OUT_TYPE: &'static str = remote_desktop::Start::OUT_TYPE;
}

/// `ScreenCast.OpenPipeWireRemote()`.
struct OpenPipeWireRemoteSpec;

impl MethodSpec for OpenPipeWireRemoteSpec {
    const INTERFACE_NAME: &'static str = screen_cast::OpenPipeWireRemote::INTERFACE_NAME;
    const METHOD_NAME: &'static str = screen_cast::OpenPipeWireRemote::METHOD_NAME;
    const IN_TYPE: &'static str = screen_cast::OpenPipeWireRemote::IN_TYPE;
    const OUT_TYPE: &'static str = screen_cast::OpenPipeWireRemote::OUT_TYPE;
}

/// `PendingStream`: a stream that the portal reported, before the PipeWire
/// remote is open.
#[derive(Clone, Debug)]
struct PendingStream {
    pipewire_node_id: u32,
    mapping_id: String,
    initial_rect: DesktopRect,
}

/// `StreamInfo`.
struct StreamInfo {
    stream: Rc<Stream>,
    initial_rect: DesktopRect,
}

/// The two requests of `Init()`. The C++ callbacks hold a pointer to the
/// `unique_ptr` of the request, and this is the same slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RequestSlot {
    SelectSources,
    Start,
}

/// The members of the manager that change.
#[derive(Default)]
struct State {
    /// `pending_streams_`.
    pending_streams: Vec<PendingStream>,
    /// `streams_`: screen ID => stream.
    streams: BTreeMap<ScreenId, StreamInfo>,
    /// `init_callback_`.
    init_callback: Option<InitCallback>,
    /// `remote_desktop_session_handle_`.
    remote_desktop_session_handle: ObjectPath,
    /// `connection_`. Default-constructed until `init()` is called.
    connection: GDBusConnectionRef,
    /// `pipewire_fd_`. `None` if it is not valid.
    pipewire_fd: Option<OwnedFd>,
    /// `clipboard_enabled_`.
    clipboard_enabled: bool,
    /// `select_sources_request_`.
    select_sources_request: Option<ScopedPortalRequest>,
    /// `start_request_`.
    start_request: Option<ScopedPortalRequest>,
}

/// The shared part of the manager, which the callbacks reach through a `Weak`.
struct Inner {
    /// `weak_ptr_factory_`: the weak pointer to this object.
    self_weak: Weak<Inner>,
    /// The sequence of the streams. The streams post their tasks to it.
    queue: TaskQueue,
    /// Makes the webrtc screen-cast stream of each new PipeWire stream. The C++
    /// `DefaultScreenCastStream` is not ported, so the caller supplies it.
    stream_factory: Box<dyn Fn() -> Box<dyn ScreenCastStream>>,
    state: RefCell<State>,
    observers: ObserverList<dyn Observer<Stream>>,
}

/// A class that creates the PipeWire streams of the XDG desktop portal, and
/// gives each one a screen ID. The screen ID of a stream is its PipeWire node
/// ID.
///
/// The current implementation does not support adding or removing virtual
/// streams after the stream manager is initialized.
pub struct PortalCaptureStreamManager {
    inner: Rc<Inner>,
}

/// A weak pointer to a [`PortalCaptureStreamManager`]: `GetWeakPtr()`.
#[derive(Clone)]
pub struct WeakPortalCaptureStreamManager {
    inner: Weak<Inner>,
}

impl WeakPortalCaptureStreamManager {
    /// Returns the manager if it still exists.
    pub fn upgrade(&self) -> Option<PortalCaptureStreamManager> {
        self.inner
            .upgrade()
            .map(|inner| PortalCaptureStreamManager { inner })
    }
}

/// The object path of the portal, `kPortalObjectPath`.
fn portal_object_path() -> Result<ObjectPathCStr<'static>, Loggable> {
    ObjectPathCStr::try_from(K_PORTAL_OBJECT_PATH)
}

/// The `a{sv}` of `EmptyArrayOf<"{sv}">()`.
fn empty_options() -> Result<GVariantRef, Loggable> {
    GVariantRef::new_array(&Type::new("{sv}"), Vec::new())
}

/// The options of `RemoteDesktop.Start`: the handle token.
fn start_options(token: &str) -> Result<GVariantRef, Loggable> {
    let mut builder = GVariantDictBuilder::new();
    builder.add("handle_token", &token)?;
    builder.build()
}

/// The arguments of `RemoteDesktop.Start(session, parent_window, options)`:
/// `(osa{sv})`, with an empty parent window.
fn start_arguments(session: &ObjectPath, options: GVariantRef) -> Result<GVariantRef, Loggable> {
    Ok(GVariantRef::new_tuple(vec![
        GVariantRef::from_value(session)?,
        GVariantRef::from_value(&"")?,
        options,
    ]))
}

impl Inner {
    fn weak(&self) -> Weak<Inner> {
        self.self_weak.clone()
    }

    /// `CheckInitResultAndContinue()`: the callback of a call or a request. On
    /// success it calls `success`, and on failure it reports `error_context`
    /// with the error. If `request` is set, that request is reset first. It
    /// does nothing if the manager is gone.
    fn check_init_result_and_continue<T: 'static>(
        &self,
        success: fn(&Inner, T),
        request: Option<RequestSlot>,
        error_context: &'static str,
    ) -> CallCallback<T> {
        let weak = self.weak();
        Box::new(move |result: Result<T, Loggable>| {
            let Some(that) = weak.upgrade() else {
                return;
            };
            if let Some(slot) = request {
                // The request is dropped outside of the borrow.
                let old = that.take_request(slot);
                drop(old);
            }
            match result {
                Ok(value) => success(&that, value),
                Err(error) => that.on_init_error(error_context, error),
            }
        })
    }

    /// `ResetRequestOnFailure()`: the callback of a call. It does nothing on
    /// success. On failure it resets `request` and reports `error_context`.
    fn reset_request_on_failure<T: 'static>(
        &self,
        request: RequestSlot,
        error_context: &'static str,
    ) -> CallCallback<T> {
        let weak = self.weak();
        Box::new(move |result: Result<T, Loggable>| {
            let Some(that) = weak.upgrade() else {
                return;
            };
            if let Err(error) = result {
                let old = that.take_request(request);
                drop(old);
                that.on_init_error(error_context, error);
            }
        })
    }

    /// Takes the request of `slot` out of the state, and returns it. The
    /// caller drops it outside of the borrow.
    fn take_request(&self, slot: RequestSlot) -> Option<ScopedPortalRequest> {
        let mut st = self.state.borrow_mut();
        match slot {
            RequestSlot::SelectSources => st.select_sources_request.take(),
            RequestSlot::Start => st.start_request.take(),
        }
    }

    /// `OnInitError()`: runs the init callback, if it has not run yet, with the
    /// message and the context of the error.
    fn on_init_error(&self, error_message: &str, error_context: Loggable) {
        let callback = self.state.borrow_mut().init_callback.take();
        if let Some(callback) = callback {
            callback(Err(format!(
                "{error_message}: {}",
                error_context.to_log_string()
            )));
        }
    }

    /// Reports `error_context` for a request whose options can not be made,
    /// and resets the request in `slot`.
    fn fail_request(&self, slot: RequestSlot, error_message: &str, error_context: Loggable) {
        let old = self.take_request(slot);
        drop(old);
        self.on_init_error(error_message, error_context);
    }

    /// `OnSelectSourcesResponse()`: starts the RemoteDesktop session.
    fn on_select_sources_response(&self, _result: GVariantRef) {
        const ERROR: &str = "RemoteDesktop.Start failed";
        let connection = self.state.borrow().connection.clone();
        let request = ScopedPortalRequest::new(
            connection.clone(),
            self.check_init_result_and_continue(
                Inner::on_start_response,
                Some(RequestSlot::Start),
                ERROR,
            ),
        );
        let token = request.token().to_owned();
        let old = self.state.borrow_mut().start_request.replace(request);
        drop(old);

        let options = match start_options(&token) {
            Ok(options) => options,
            Err(error) => return self.fail_request(RequestSlot::Start, ERROR, error),
        };
        let session = self.state.borrow().remote_desktop_session_handle.clone();
        let arguments = match start_arguments(&session, options) {
            Ok(arguments) => arguments,
            Err(error) => return self.fail_request(RequestSlot::Start, ERROR, error),
        };
        let path = match portal_object_path() {
            Ok(path) => path,
            Err(error) => return self.fail_request(RequestSlot::Start, ERROR, error),
        };
        connection.call_method::<StartSpec, GVariantRef, (ObjectPath,)>(
            Some(K_PORTAL_BUS_NAME),
            path,
            &arguments,
            self.reset_request_on_failure(RequestSlot::Start, ERROR),
            CallOptions::default(),
        );
    }

    /// `OnStartResponse()`: reads the clipboard flag and the streams of the
    /// reply, then opens the PipeWire remote.
    fn on_start_response(&self, result: GVariantRef) {
        const ERROR: &str = "ScreenCast.OpenPipeWireRemote failed";
        let clipboard_enabled =
            read_gvariant_dict_value::<bool>(&result, "clipboard_enabled").unwrap_or(false);
        self.state.borrow_mut().clipboard_enabled = clipboard_enabled;

        // Array of {pipewire_node_id, options}. See
        // https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html#org-freedesktop-portal-screencast-start
        let Some(streams_variant) = result.look_up(&"streams") else {
            // The C++ logs an error here, and the callback is not run.
            return;
        };
        let Ok(streams) = streams_variant.into_value::<Boxed<Vec<(u32, GVariantRef)>>>() else {
            return;
        };

        let mut pending = Vec::new();
        for (pipewire_node_id, options) in streams.value {
            // Some DEs do not support mapping IDs, in which case the ID is empty.
            let mapping_id =
                read_gvariant_dict_value::<String>(&options, "mapping_id").unwrap_or_default();
            // KDE can currently only negotiate stream format at 1920x1080:
            // https://bugs.kde.org/show_bug.cgi?id=512620
            let mut initial_rect =
                match read_gvariant_dict_value::<(i32, i32)>(&options, "position") {
                    Ok((x, y)) => DesktopRect::make_xywh(
                        x,
                        y,
                        DEFAULT_RESOLUTION.width(),
                        DEFAULT_RESOLUTION.height(),
                    ),
                    Err(_) => DesktopRect::make_size(DEFAULT_RESOLUTION),
                };
            if let Ok((width, height)) = read_gvariant_dict_value::<(i32, i32)>(&options, "size") {
                initial_rect =
                    DesktopRect::make_xywh(initial_rect.left(), initial_rect.top(), width, height);
            }
            pending.push(PendingStream {
                pipewire_node_id,
                mapping_id,
                initial_rect,
            });
        }

        if pending.is_empty() {
            self.on_init_error(
                "RemoteDesktop.Start response error",
                Loggable::new(from_here!(), "Response contains no streams.".to_owned()),
            );
            return;
        }
        self.state.borrow_mut().pending_streams.extend(pending);

        let (connection, session) = {
            let st = self.state.borrow();
            (
                st.connection.clone(),
                st.remote_desktop_session_handle.clone(),
            )
        };
        let path = match portal_object_path() {
            Ok(path) => path,
            Err(error) => return self.on_init_error(ERROR, error),
        };
        let empty = match empty_options() {
            Ok(empty) => empty,
            Err(error) => return self.on_init_error(ERROR, error),
        };
        let arguments = (session, empty);
        connection.call_method_returning_fds::<OpenPipeWireRemoteSpec, _, (i32,)>(
            Some(K_PORTAL_BUS_NAME),
            path,
            &arguments,
            self.check_init_result_and_continue(Inner::on_pipewire_stream_opened, None, ERROR),
            CallOptions::default(),
        );
    }

    /// `OnPipeWireStreamOpened()`: makes a stream for each pending stream.
    fn on_pipewire_stream_opened(&self, result: ((i32,), GDBusFdList)) {
        let ((handle,), fd_list) = result;
        let fds = fd_list.into_fds();
        let pipewire_fd = usize::try_from(handle)
            .ok()
            .and_then(|index| fds.into_iter().nth(index));
        let raw_fd = pipewire_fd.as_ref().map(|fd| fd.as_raw_fd());
        let old = std::mem::replace(&mut self.state.borrow_mut().pipewire_fd, pipewire_fd);
        drop(old);
        let Some(raw_fd) = raw_fd else {
            self.on_init_error(
                "Failed to get PipeWire stream FD",
                Loggable::new(from_here!(), "Handle not present in FD list".to_owned()),
            );
            return;
        };

        let pending = std::mem::take(&mut self.state.borrow_mut().pending_streams);
        for pending_stream in pending {
            let mut stream = PipewireCaptureStream::new(
                self.queue.clone(),
                (self.stream_factory)(),
                FrameRateUpdateMode::InPlace,
                None,
            );
            let screen_id = ScreenId::from(pending_stream.pipewire_node_id);
            stream.set_pipewire_stream(
                pending_stream.pipewire_node_id,
                DesktopSize::default(),
                &pending_stream.mapping_id,
                raw_fd,
            );
            stream.set_screen_id(screen_id);
            stream.start_video_capture();

            let stream = Rc::new(RefCell::new(stream));
            let weak_stream = Rc::downgrade(&stream);
            let old = self.state.borrow_mut().streams.insert(
                screen_id,
                StreamInfo {
                    stream,
                    initial_rect: pending_stream.initial_rect,
                },
            );
            drop(old);
            self.observers
                .notify(|observer| observer.on_pipewire_capture_stream_added(weak_stream.clone()));
        }

        let callback = self.state.borrow_mut().init_callback.take();
        if let Some(callback) = callback {
            callback(Ok(()));
        }
    }
}

impl PortalCaptureStreamManager {
    /// Creates a manager. `queue` is the sequence of the streams, and
    /// `stream_factory` makes the webrtc screen-cast stream of each new stream.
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

    /// `Init()`: selects the sources of the session, then starts it. Must be
    /// called once before the other methods. `create_virtual_monitor` selects a
    /// new virtual monitor instead of the existing monitors. `connection` is
    /// cloned, since the port has no raw pointer to keep.
    pub fn init(
        &self,
        create_virtual_monitor: bool,
        connection: &GDBusConnectionRef,
        remote_desktop_session_handle: ObjectPath,
        callback: InitCallback,
    ) {
        const ERROR: &str = "ScreenCast.SelectSources failed";
        let inner = &self.inner;
        {
            let mut st = inner.state.borrow_mut();
            st.clipboard_enabled = false;
            st.connection = connection.clone();
            st.remote_desktop_session_handle = remote_desktop_session_handle.clone();
            st.init_callback = Some(callback);
        }

        let request = ScopedPortalRequest::new(
            connection.clone(),
            inner.check_init_result_and_continue(
                Inner::on_select_sources_response,
                Some(RequestSlot::SelectSources),
                ERROR,
            ),
        );
        let token = request.token().to_owned();
        let old = inner
            .state
            .borrow_mut()
            .select_sources_request
            .replace(request);
        drop(old);

        // https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html#org-freedesktop-portal-screencast-availablesourcetypes
        let types = if create_virtual_monitor {
            SOURCE_TYPE_VIRTUAL
        } else {
            SOURCE_TYPE_MONITOR
        };
        let options = match build_select_sources_options(&token, types) {
            Ok(options) => options,
            Err(error) => {
                return inner.fail_request(RequestSlot::SelectSources, ERROR, error);
            }
        };
        let session = inner.state.borrow().remote_desktop_session_handle.clone();
        let path = match portal_object_path() {
            Ok(path) => path,
            Err(error) => {
                return inner.fail_request(RequestSlot::SelectSources, ERROR, error);
            }
        };
        let arguments = (session, options);
        connection.call_method::<SelectSourcesSpec, _, (ObjectPath,)>(
            Some(K_PORTAL_BUS_NAME),
            path,
            &arguments,
            inner.reset_request_on_failure(RequestSlot::SelectSources, ERROR),
            CallOptions::default(),
        );
    }

    /// `RemoveObserver()`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer<Stream>>) {
        self.inner.observers.remove(observer);
    }

    /// `GetActiveStreamInitialRects()`: the initial rectangle of each active
    /// stream. The rectangles are copies, which the portal does not update.
    pub fn get_active_stream_initial_rects(&self) -> BTreeMap<ScreenId, DesktopRect> {
        self.inner
            .state
            .borrow()
            .streams
            .iter()
            .map(|(screen_id, info)| (*screen_id, info.initial_rect))
            .collect()
    }

    /// `clipboard_enabled()`: whether the portal reported the clipboard as
    /// enabled.
    pub fn clipboard_enabled(&self) -> bool {
        self.inner.state.borrow().clipboard_enabled
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> WeakPortalCaptureStreamManager {
        WeakPortalCaptureStreamManager {
            inner: Rc::downgrade(&self.inner),
        }
    }
}

/// The options of `ScreenCast.SelectSources`: the handle token, `multiple`,
/// the source types and the cursor mode.
fn build_select_sources_options(token: &str, types: u32) -> Result<GVariantRef, Loggable> {
    let mut builder = GVariantDictBuilder::new();
    builder.add("handle_token", &token)?;
    builder.add("multiple", &true)?;
    builder.add("types", &types)?;
    builder.add("cursor_mode", &CURSOR_MODE_METADATA)?;
    builder.build()
}

impl CaptureStreamManager for PortalCaptureStreamManager {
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

    /// `AddVirtualStream()`: not supported. The C++ code is `NOTREACHED()`.
    ///
    /// # Panics
    ///
    /// Always, since the C++ code is `NOTREACHED()`.
    fn add_virtual_stream(
        &mut self,
        _initial_resolution: &ScreenResolution,
        _callback: AddStreamCallback<Stream>,
    ) {
        panic!("Adding virtual stream is not supported.");
    }

    /// `RemoveVirtualStream()`: not supported. The C++ code is `NOTREACHED()`.
    ///
    /// # Panics
    ///
    /// Always, since the C++ code is `NOTREACHED()`.
    fn remove_virtual_stream(&mut self, _screen_id: ScreenId) {
        panic!("Removing virtual stream is not supported.");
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
