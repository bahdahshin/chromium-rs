// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/cicerone/cicerone_client.h` and
//! `cicerone_client.cc`: the client trait, its D-Bus implementation, and the
//! global instance.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_dbus_s1::dbus_callback::{DBusMethodCallback, WaitForServiceToBeAvailableCallback};
use chromeos_dbus_s1::dbus_client::DBusClient;
use chromium_base::observers::ObserverList;
use chromium_proto::wire::Message as WireMessage;
use dbus_s1::message::{MessageReader, MessageWriter, MethodCall, Response, Signal};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;

use crate::method::Method;
use crate::observer::CiceroneObserver;
use crate::service::{deliver_signal, name_owner_changed};
use crate::signals::{ConnectedSignals, SignalKind};
use crate::spec::CiceroneSpec;

/// The client of the Cicerone service. Port of the abstract `CiceroneClient`.
///
/// A method call takes a `callback` that gets the decoded reply, or `None` if
/// the call failed, timed out, or could not be encoded.
pub trait CiceroneClient<S: CiceroneSpec> {
    /// Adds an observer. Adding one that is already added has no effect.
    fn add_observer(&self, observer: &Rc<dyn CiceroneObserver<S>>);

    /// Removes an observer if added.
    fn remove_observer(&self, observer: &Rc<dyn CiceroneObserver<S>>);

    /// `IsContainerStartedSignalConnected` must return true before
    /// `StartLxdContainer` is called.
    fn is_container_started_signal_connected(&self) -> bool;

    /// `IsContainerShutdownSignalConnected` must return true before
    /// `StartLxdContainer` is called.
    fn is_container_shutdown_signal_connected(&self) -> bool;

    /// Should be true prior to calling `CreateLxdContainer` or
    /// `StartLxdContainer`.
    fn is_lxd_container_created_signal_connected(&self) -> bool;

    /// Should be true prior to calling `DeleteLxdContainer`.
    fn is_lxd_container_deleted_signal_connected(&self) -> bool;

    /// Should be true prior to calling `CreateLxdContainer` or
    /// `StartLxdContainer`.
    fn is_lxd_container_downloading_signal_connected(&self) -> bool;

    /// Should be true prior to calling `CreateLxdContainer` or
    /// `StartLxdContainer`.
    fn is_tremplin_started_signal_connected(&self) -> bool;

    /// Should be true prior to calling `StartLxdContainer` in async mode.
    fn is_lxd_container_starting_signal_connected(&self) -> bool;

    /// Should be true prior to calling `ExportLxdContainer`.
    fn is_export_lxd_container_progress_signal_connected(&self) -> bool;

    /// Should be true prior to calling `ImportLxdContainer`.
    fn is_import_lxd_container_progress_signal_connected(&self) -> bool;

    /// Should be true before expecting to receive `PendingAppListUpdatesSignal`.
    fn is_pending_app_list_updates_signal_connected(&self) -> bool;

    /// Should be true prior to calling `StartLxd`.
    fn is_start_lxd_progress_signal_connected(&self) -> bool;

    /// Should be true prior to calling `AddFileWatch`.
    fn is_file_watch_triggered_signal_connected(&self) -> bool;

    /// Should be true before expecting to receive `LowDiskSpaceTriggeredSignal`.
    fn is_low_disk_space_triggered_signal_connected(&self) -> bool;

    /// Should be true before expecting to receive `InhibitScreensaverSignal`.
    fn is_inhibit_screensaver_signal_connected(&self) -> bool;

    /// Should be true before expecting to receive `UninhibitScreensaverSignal`.
    fn is_uninhibit_screensaver_signal_connected(&self) -> bool;

    /// Launches an application inside a running Container.
    fn launch_container_application<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Gets application icons from inside a Container.
    fn get_container_app_icons<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Creates a new Lxd Container. `Observer::on_lxd_container_created` is
    /// called on completion, and `on_lxd_container_downloading` for progress.
    fn create_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Deletes an Lxd Container. `Observer::on_lxd_container_deleted` is called
    /// on completion.
    fn delete_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Starts a new Lxd Container.
    fn start_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Stops a running Lxd Container.
    fn stop_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Gets the Lxd container username.
    fn get_lxd_container_username<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Sets the Lxd container user, creating it if needed.
    fn set_up_lxd_container_user<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Exports the Lxd container.
    fn export_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Imports the Lxd container.
    fn import_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Cancels the in progress Lxd container export.
    fn cancel_export_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Cancels the in progress Lxd container import.
    fn cancel_import_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Configures the container to allow sideloading Android apps into Arc.
    fn configure_for_arc_sideload<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Starts LXD.
    fn start_lxd<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Adds a file watcher. Used by FilesApp.
    fn add_file_watch<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Removes a file watch.
    fn remove_file_watch<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Looks up vsh session data such as container shell pid.
    fn get_vsh_session<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Attaches a USB device to a LXD container.
    fn attach_usb_to_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Detaches a USB device from a LXD container.
    fn detach_usb_from_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Sends the files that the user selected in the SelectFile dialog. No
    /// reply is expected.
    fn file_selected<Sig: WireMessage>(&self, signal: &Sig);

    /// Lists the containers Cicerone knows about.
    fn list_running_containers<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Queries Garcon for info about the current session.
    fn get_garcon_session_info<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Updates the VM devices available for a LXD container.
    fn update_container_devices<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    );

    /// Registers `callback` to run when the Cicerone service becomes available.
    /// If the service is already available, `callback` runs once asynchronously
    /// with true. Otherwise it runs once when the service becomes available. If
    /// the client is not initialized, there is no bus and `callback` is dropped
    /// without running.
    fn wait_for_service_to_be_available(&self, callback: WaitForServiceToBeAvailableCallback);
}

/// The state that the D-Bus callbacks share. They hold it weakly, so that a
/// callback that runs after the client is gone does nothing.
struct Shared<T: Transport, S: CiceroneSpec> {
    bus: RefCell<Option<Rc<Bus<T>>>>,
    proxy: RefCell<Option<Rc<ObjectProxy<T>>>>,
    observers: ObserverList<dyn CiceroneObserver<S>>,
    connected: RefCell<ConnectedSignals>,
}

/// Port of `CiceroneClientImpl`: the D-Bus client of the Cicerone service.
pub struct CiceroneClientImpl<T: Transport, S: CiceroneSpec> {
    shared: Rc<Shared<T, S>>,
}

impl<T: Transport, S: CiceroneSpec> CiceroneClientImpl<T, S> {
    /// Makes a client that is not connected to a bus yet. [`DBusClient::init`]
    /// connects it.
    pub fn new() -> Self {
        Self {
            shared: Rc::new(Shared {
                bus: RefCell::new(None),
                proxy: RefCell::new(None),
                observers: ObserverList::default(),
                connected: RefCell::new(ConnectedSignals::new()),
            }),
        }
    }
}

impl<T: Transport, S: CiceroneSpec> Default for CiceroneClientImpl<T, S> {
    fn default() -> Self {
        Self::new()
    }
}

/// Parses the reply of a method call. A reply that does not parse is `None`.
fn parse_reply<T: Transport, R: WireMessage>(response: &Response<T>) -> Option<R> {
    let mut reply = R::default();
    let mut reader = MessageReader::new(Some(&**response));
    if reader.pop_array_of_bytes_as_proto(&mut reply) {
        Some(reply)
    } else {
        None
    }
}

/// Parses the payload of a signal. A payload that does not parse is `None`.
fn parse_signal<T: Transport, P: WireMessage>(signal: &Signal<T>) -> Option<P> {
    let mut proto = P::default();
    let mut reader = MessageReader::new(Some(&**signal));
    if reader.pop_array_of_bytes_as_proto(&mut proto) {
        Some(proto)
    } else {
        None
    }
}

impl<T: Transport, S: CiceroneSpec> Shared<T, S> {
    fn proxy(&self) -> Option<Rc<ObjectProxy<T>>> {
        self.proxy.borrow().clone()
    }

    /// Runs `task` on the origin task runner, as C++ posts to the current
    /// default task runner. Without a bus the task is dropped.
    fn post_to_origin(&self, task: impl FnOnce() + 'static) {
        let queue = self
            .bus
            .borrow()
            .as_ref()
            .and_then(|bus| bus.get_origin_task_runner());
        if let Some(queue) = queue {
            queue.post(task);
        }
    }

    /// Calls back with no reply, later, as the C++ wrappers do when the request
    /// cannot be encoded.
    fn reply_none_later<R: 'static>(&self, callback: DBusMethodCallback<R>) {
        self.post_to_origin(move || callback(None));
    }

    /// Calls `method` with `request` and passes the decoded reply to
    /// `callback`. This is the body that every typed wrapper shares.
    fn call_proto<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        method: Method,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        let mut method_call = MethodCall::<T>::new(S::interface_name(), S::method_name(method));
        let mut writer = MessageWriter::new(Some(&mut *method_call));
        if !writer.append_proto_as_array_of_bytes(request) {
            self.reply_none_later(callback);
            return;
        }
        let Some(proxy) = self.proxy() else {
            self.reply_none_later(callback);
            return;
        };
        proxy.call_method(
            &mut method_call,
            method.timeout_ms(),
            Box::new(move |response: Option<&Response<T>>| {
                callback(response.and_then(parse_reply::<T, Resp>));
            }),
        );
    }

    /// Sends `signal` as a method call with no reply, as `FileSelected` does.
    fn send_signal<Sig: WireMessage>(&self, method: Method, signal: &Sig) {
        let mut method_call = MethodCall::<T>::new(S::interface_name(), S::method_name(method));
        let mut writer = MessageWriter::new(Some(&mut *method_call));
        if !writer.append_proto_as_array_of_bytes(signal) {
            return;
        }
        let Some(proxy) = self.proxy() else {
            return;
        };
        proxy.call_method(
            &mut method_call,
            method.timeout_ms(),
            Box::new(|_: Option<&Response<T>>| {}),
        );
    }

    /// `NameOwnerChangedReceived`.
    fn name_owner_changed_received(&self, old_owner: &str, new_owner: &str) {
        name_owner_changed(&self.observers, old_owner, new_owner);
    }

    /// `OnSignalConnected`: records the result of a connection attempt.
    fn on_signal_connected(&self, interface_name: &str, signal_name: &str, is_connected: bool) {
        debug_assert_eq!(interface_name, S::interface_name());
        // The C++ code logs an error when `is_connected` is false.
        let kind = SignalKind::ALL
            .into_iter()
            .find(|kind| S::signal_name(*kind) == signal_name);
        // C++ `NOTREACHED()` for an unknown name: nothing changes.
        if let Some(kind) = kind {
            self.connected
                .borrow_mut()
                .on_signal_connected(kind, is_connected);
        }
    }

    fn on_container_started_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::ContainerStartedSignal>(signal),
            |o, p| o.on_container_started(p),
        );
    }

    fn on_container_shutdown_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::ContainerShutdownSignal>(signal),
            |o, p| o.on_container_shutdown(p),
        );
    }

    fn on_lxd_container_created_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::LxdContainerCreatedSignal>(signal),
            |o, p| o.on_lxd_container_created(p),
        );
    }

    fn on_lxd_container_deleted_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::LxdContainerDeletedSignal>(signal),
            |o, p| o.on_lxd_container_deleted(p),
        );
    }

    fn on_lxd_container_downloading_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::LxdContainerDownloadingSignal>(signal),
            |o, p| o.on_lxd_container_downloading(p),
        );
    }

    fn on_tremplin_started_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::TremplinStartedSignal>(signal),
            |o, p| o.on_tremplin_started(p),
        );
    }

    fn on_lxd_container_starting_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::LxdContainerStartingSignal>(signal),
            |o, p| o.on_lxd_container_starting(p),
        );
    }

    fn on_export_lxd_container_progress_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::ExportLxdContainerProgressSignal>(signal),
            |o, p| o.on_export_lxd_container_progress(p),
        );
    }

    fn on_import_lxd_container_progress_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::ImportLxdContainerProgressSignal>(signal),
            |o, p| o.on_import_lxd_container_progress(p),
        );
    }

    fn on_pending_app_list_updates_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::PendingAppListUpdatesSignal>(signal),
            |o, p| o.on_pending_app_list_updates(p),
        );
    }

    fn on_start_lxd_progress_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::StartLxdProgressSignal>(signal),
            |o, p| o.on_start_lxd_progress(p),
        );
    }

    fn on_file_watch_triggered_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::FileWatchTriggeredSignal>(signal),
            |o, p| o.on_file_watch_triggered(p),
        );
    }

    fn on_low_disk_space_triggered_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::LowDiskSpaceTriggeredSignal>(signal),
            |o, p| o.on_low_disk_space_triggered(p),
        );
    }

    fn on_inhibit_screensaver_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::InhibitScreensaverSignal>(signal),
            |o, p| o.on_inhibit_screensaver(p),
        );
    }

    fn on_uninhibit_screensaver_signal(&self, signal: &Signal<T>) {
        deliver_signal(
            &self.observers,
            parse_signal::<T, S::UninhibitScreensaverSignal>(signal),
            |o, p| o.on_uninhibit_screensaver(p),
        );
    }
}

/// The callback that the proxy runs for each signal it receives.
type SignalCallback<T> = Rc<dyn Fn(&Signal<T>)>;

/// Connects one signal of the Cicerone interface. `handler` runs with the
/// client, if it still exists, and the connection result goes to
/// `on_signal_connected`.
fn connect_signal<T: Transport, S: CiceroneSpec>(
    proxy: &Rc<ObjectProxy<T>>,
    weak: &Weak<Shared<T, S>>,
    kind: SignalKind,
    handler: fn(&Shared<T, S>, &Signal<T>),
) {
    let weak_signal = weak.clone();
    let on_signal: SignalCallback<T> = Rc::new(move |signal: &Signal<T>| {
        if let Some(shared) = weak_signal.upgrade() {
            handler(&shared, signal);
        }
    });
    let weak_connected = weak.clone();
    proxy.connect_to_signal(
        S::interface_name(),
        S::signal_name(kind),
        on_signal,
        Box::new(
            move |interface_name: &str, signal_name: &str, is_connected: bool| {
                if let Some(shared) = weak_connected.upgrade() {
                    shared.on_signal_connected(interface_name, signal_name, is_connected);
                }
            },
        ),
    );
}

impl<T: Transport, S: CiceroneSpec> DBusClient for CiceroneClientImpl<T, S> {
    type Transport = T;

    /// `CiceroneClientImpl::Init`: gets the proxy of the service, watches its
    /// owner, and connects its 15 signals.
    fn init(&mut self, bus: &Rc<Bus<T>>) {
        *self.shared.bus.borrow_mut() = Some(bus.clone());
        let proxy = bus.get_object_proxy(S::service_name(), &ObjectPath::new(S::service_path()));
        *self.shared.proxy.borrow_mut() = Some(proxy.clone());

        let weak = Rc::downgrade(&self.shared);
        let weak_owner = weak.clone();
        proxy.set_name_owner_changed_callback(Rc::new(move |old_owner: &str, new_owner: &str| {
            if let Some(shared) = weak_owner.upgrade() {
                shared.name_owner_changed_received(old_owner, new_owner);
            }
        }));

        connect_signal(
            &proxy,
            &weak,
            SignalKind::ContainerStarted,
            Shared::on_container_started_signal,
        );
        connect_signal(
            &proxy,
            &weak,
            SignalKind::ContainerShutdown,
            Shared::on_container_shutdown_signal,
        );
        connect_signal(
            &proxy,
            &weak,
            SignalKind::LxdContainerCreated,
            Shared::on_lxd_container_created_signal,
        );
        connect_signal(
            &proxy,
            &weak,
            SignalKind::LxdContainerDeleted,
            Shared::on_lxd_container_deleted_signal,
        );
        connect_signal(
            &proxy,
            &weak,
            SignalKind::LxdContainerDownloading,
            Shared::on_lxd_container_downloading_signal,
        );
        connect_signal(
            &proxy,
            &weak,
            SignalKind::TremplinStarted,
            Shared::on_tremplin_started_signal,
        );
        connect_signal(
            &proxy,
            &weak,
            SignalKind::LxdContainerStarting,
            Shared::on_lxd_container_starting_signal,
        );
        connect_signal(
            &proxy,
            &weak,
            SignalKind::ExportLxdContainerProgress,
            Shared::on_export_lxd_container_progress_signal,
        );
        connect_signal(
            &proxy,
            &weak,
            SignalKind::ImportLxdContainerProgress,
            Shared::on_import_lxd_container_progress_signal,
        );
        connect_signal(
            &proxy,
            &weak,
            SignalKind::PendingAppListUpdates,
            Shared::on_pending_app_list_updates_signal,
        );
        connect_signal(
            &proxy,
            &weak,
            SignalKind::StartLxdProgress,
            Shared::on_start_lxd_progress_signal,
        );
        connect_signal(
            &proxy,
            &weak,
            SignalKind::FileWatchTriggered,
            Shared::on_file_watch_triggered_signal,
        );
        connect_signal(
            &proxy,
            &weak,
            SignalKind::LowDiskSpaceTriggered,
            Shared::on_low_disk_space_triggered_signal,
        );
        connect_signal(
            &proxy,
            &weak,
            SignalKind::InhibitScreensaver,
            Shared::on_inhibit_screensaver_signal,
        );
        connect_signal(
            &proxy,
            &weak,
            SignalKind::UninhibitScreensaver,
            Shared::on_uninhibit_screensaver_signal,
        );
    }
}

impl<T: Transport, S: CiceroneSpec> CiceroneClient<S> for CiceroneClientImpl<T, S> {
    fn add_observer(&self, observer: &Rc<dyn CiceroneObserver<S>>) {
        self.shared.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn CiceroneObserver<S>>) {
        self.shared.observers.remove(observer);
    }

    fn is_container_started_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::ContainerStarted)
    }

    fn is_container_shutdown_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::ContainerShutdown)
    }

    fn is_lxd_container_created_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::LxdContainerCreated)
    }

    fn is_lxd_container_deleted_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::LxdContainerDeleted)
    }

    fn is_lxd_container_downloading_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::LxdContainerDownloading)
    }

    fn is_tremplin_started_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::TremplinStarted)
    }

    fn is_lxd_container_starting_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::LxdContainerStarting)
    }

    fn is_export_lxd_container_progress_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::ExportLxdContainerProgress)
    }

    fn is_import_lxd_container_progress_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::ImportLxdContainerProgress)
    }

    fn is_pending_app_list_updates_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::PendingAppListUpdates)
    }

    fn is_start_lxd_progress_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::StartLxdProgress)
    }

    fn is_file_watch_triggered_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::FileWatchTriggered)
    }

    fn is_low_disk_space_triggered_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::LowDiskSpaceTriggered)
    }

    fn is_inhibit_screensaver_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::InhibitScreensaver)
    }

    fn is_uninhibit_screensaver_signal_connected(&self) -> bool {
        self.shared
            .connected
            .borrow()
            .is_connected(SignalKind::UninhibitScreensaver)
    }

    fn launch_container_application<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::LaunchContainerApplication, request, callback);
    }

    fn get_container_app_icons<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::GetContainerAppIcons, request, callback);
    }

    fn create_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::CreateLxdContainer, request, callback);
    }

    fn delete_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::DeleteLxdContainer, request, callback);
    }

    fn start_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::StartLxdContainer, request, callback);
    }

    fn stop_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::StopLxdContainer, request, callback);
    }

    fn get_lxd_container_username<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::GetLxdContainerUsername, request, callback);
    }

    fn set_up_lxd_container_user<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::SetUpLxdContainerUser, request, callback);
    }

    fn export_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::ExportLxdContainer, request, callback);
    }

    fn import_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::ImportLxdContainer, request, callback);
    }

    fn cancel_export_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::CancelExportLxdContainer, request, callback);
    }

    fn cancel_import_lxd_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::CancelImportLxdContainer, request, callback);
    }

    fn configure_for_arc_sideload<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::ConfigureForArcSideload, request, callback);
    }

    fn start_lxd<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared.call_proto(Method::StartLxd, request, callback);
    }

    fn add_file_watch<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::AddFileWatch, request, callback);
    }

    fn remove_file_watch<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::RemoveFileWatch, request, callback);
    }

    fn get_vsh_session<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::GetVshSession, request, callback);
    }

    fn attach_usb_to_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::AttachUsbToContainer, request, callback);
    }

    fn detach_usb_from_container<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::DetachUsbFromContainer, request, callback);
    }

    fn file_selected<Sig: WireMessage>(&self, signal: &Sig) {
        self.shared.send_signal(Method::FileSelected, signal);
    }

    fn list_running_containers<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::ListRunningContainers, request, callback);
    }

    fn get_garcon_session_info<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::GetGarconSessionInfo, request, callback);
    }

    fn update_container_devices<Req: WireMessage, Resp: WireMessage + 'static>(
        &self,
        request: &Req,
        callback: DBusMethodCallback<Resp>,
    ) {
        self.shared
            .call_proto(Method::UpdateContainerDevices, request, callback);
    }

    fn wait_for_service_to_be_available(&self, callback: WaitForServiceToBeAvailableCallback) {
        match self.shared.proxy() {
            Some(proxy) => proxy.wait_for_service_to_be_available(callback),
            None => self.shared.post_to_origin(move || callback(false)),
        }
    }
}

thread_local! {
    /// The global instance, as `g_instance`. It holds an `Rc` of the client
    /// type that [`initialize`] made.
    static INSTANCE: RefCell<Option<Rc<dyn Any>>> = const { RefCell::new(None) };
}

/// `CiceroneClient::Initialize`: creates the global instance and connects it
/// to `bus`.
pub fn initialize<T: Transport, S: CiceroneSpec>(bus: &Rc<Bus<T>>) {
    let mut client = CiceroneClientImpl::<T, S>::new();
    client.init(bus);
    let instance: Rc<dyn Any> = Rc::new(client);
    let old = INSTANCE.with(|slot| slot.replace(Some(instance)));
    debug_assert!(old.is_none(), "CiceroneClient is already initialized");
    drop(old);
}

/// `CiceroneClient::InitializeFake`. The fake client is `FakeCiceroneClient`,
/// which is not in this slice, so the caller says whether a fake exists
/// (`FakeCiceroneClient::Get()`) and passes the function that makes one. The
/// fake is made only if none exists yet, so a test may set its own first.
pub fn initialize_fake(fake_exists: bool, make_fake: impl FnOnce()) {
    if !fake_exists {
        make_fake();
    }
}

/// `CiceroneClient::Shutdown`: destroys the global instance, if there is one.
pub fn shutdown() {
    let old = INSTANCE.with(|slot| slot.take());
    drop(old);
}

/// `CiceroneClient::Get`: the global instance, if it was initialized with the
/// same transport and spec types. Returns `None` otherwise.
pub fn get<T: Transport, S: CiceroneSpec>() -> Option<Rc<CiceroneClientImpl<T, S>>> {
    let instance = INSTANCE.with(|slot| slot.borrow().clone())?;
    instance.downcast::<CiceroneClientImpl<T, S>>().ok()
}
