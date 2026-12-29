// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/clipboard_portal.h` and `.cc`.
//!
//! The class manages the clipboard over the `org.freedesktop.portal.Clipboard`
//! D-Bus interface for the lifetime of a remote desktop session. Its
//! per-client [`Clipboard`] objects are made by [`ClipboardPortal::create_client_proxy`].

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::event::ClipboardEvent;
use remoting_base_s1::constants::{MIME_TYPE_TEXT_UTF8, TEXT_MIME_TYPES};
use remoting_base_s1::loggable::Loggable;
use remoting_base_s2::protocol::clipboard_stub::ClipboardStub;
use remoting_host_s15::linux::gdbus_fd_list::GDBusFdList;
use remoting_host_s2::clipboard::Clipboard;
use remoting_host_s4::linux::gvariant_dict_builder::GVariantDictBuilder;
use remoting_host_s4::linux::gvariant_ref::{Boxed, GVariantRef, ObjectPath, ObjectPathCStr};
use remoting_host_s5::linux::dbus_interfaces::org_freedesktop_portal_clipboard as portal;
use remoting_host_s5::linux::fd_string_reader::FdStringReader;
use remoting_host_s7::linux::fd_string_writer::FdStringWriter;
use remoting_host_s9::linux::gdbus_connection_ref::{
    CallOptions, GDBusConnectionRef, GDBusFdList as UnixFdList, MethodSpec, SignalSpec,
    SignalSubscription,
};
use remoting_host_s9::linux::portal_utils::{
    read_gvariant_dict_value, K_PORTAL_BUS_NAME, K_PORTAL_OBJECT_PATH,
};

use super::clipboard_gnome::{
    deliver_to_client, method_spec, signal_spec, text_event, ClientSlot, ClipboardEnvironment,
};

method_spec!(SetSelectionCall, portal::SetSelection);
method_spec!(SelectionReadCall, portal::SelectionRead);
method_spec!(SelectionWriteCall, portal::SelectionWrite);
method_spec!(SelectionWriteDoneCall, portal::SelectionWriteDone);
signal_spec!(SelectionOwnerChangedSignal, portal::SelectionOwnerChanged);
signal_spec!(SelectionTransferSignal, portal::SelectionTransfer);

/// The shared state. The D-Bus callbacks and the client proxies reach it
/// through weak pointers, as the C++ `WeakPtr<ClipboardPortal>` does.
struct State {
    dbus_connection: GDBusConnectionRef,
    session_handle: ObjectPath,
    environment: Rc<dyn ClipboardEnvironment>,
    selection_owner_changed_signal: Option<Box<SignalSubscription>>,
    selection_transfer_signal: Option<Box<SignalSubscription>>,
    // The client proxy that receives the host clipboard.
    client_proxy: Option<Weak<ClientSlot>>,
    fd_string_reader: Option<Rc<RefCell<FdStringReader>>>,
    // Keyed by the serial of the transfer. `None` is a transfer whose
    // descriptor has not arrived yet.
    fd_string_writers: BTreeMap<u32, Option<FdStringWriter>>,
    // The latest known UTF-8 text on the host clipboard, either read from a
    // local app or injected by a client.
    host_clipboard_data: Option<Vec<u8>>,
    // The latest clipboard data injected by the client. It is kept so that
    // local apps can read it via SelectionTransfer after the client leaves.
    clipboard_data: Vec<u8>,
    // Counts the cancellations of the reads. The callbacks of a read check it,
    // as the C++ `read_weak_factory_` invalidates them.
    read_epoch: u64,
}

type Shared = Rc<RefCell<State>>;

/// The portal's bus object path, `kPortalObjectPath`, checked when it is used.
fn portal_object_path() -> Option<ObjectPathCStr<'static>> {
    match ObjectPathCStr::try_from(K_PORTAL_OBJECT_PATH) {
        Ok(path) => Some(path),
        Err(error) => {
            eprintln!("Invalid portal object path: {error}");
            None
        }
    }
}

/// Manages clipboard synchronization over the `org.freedesktop.portal.Clipboard`
/// D-Bus interface for the lifetime of a portal remote desktop session. Only
/// the standard "clipboard" selection is supported by the portal API. The
/// middle-click "primary" selection is not supported.
pub struct ClipboardPortal {
    state: Shared,
}

/// A per-client clipboard, which forwards to a [`ClipboardPortal`].
struct ClientProxy {
    clipboard_portal: Weak<RefCell<State>>,
    client_clipboard: Rc<ClientSlot>,
}

impl ClipboardPortal {
    /// Creates a per-client [`Clipboard`] that forwards to `clipboard_portal`.
    /// If `clipboard_portal` is `None`, portal clipboard support is not
    /// available, and the returned clipboard does nothing.
    pub fn create_client_proxy(clipboard_portal: Option<&ClipboardPortal>) -> Box<dyn Clipboard> {
        let clipboard_portal = match clipboard_portal {
            Some(portal) => portal.get_weak_ptr(),
            None => Weak::new(),
        };
        Box::new(ClientProxy {
            clipboard_portal,
            client_clipboard: Rc::new(RefCell::new(None)),
        })
    }

    /// `ClipboardPortal(connection, session_handle)`. `environment` watches the
    /// file descriptors of the transfers and reads the handles of replies.
    pub fn new(
        connection: GDBusConnectionRef,
        session_handle: ObjectPath,
        environment: Rc<dyn ClipboardEnvironment>,
    ) -> Self {
        let state: Shared = Rc::new(RefCell::new(State {
            dbus_connection: connection.clone(),
            session_handle,
            environment,
            selection_owner_changed_signal: None,
            selection_transfer_signal: None,
            client_proxy: None,
            fd_string_reader: None,
            fd_string_writers: BTreeMap::new(),
            host_clipboard_data: None,
            clipboard_data: Vec::new(),
            read_epoch: 0,
        }));

        let weak = Rc::downgrade(&state);
        let owner_changed = connection
            .signal_subscribe_spec::<SelectionOwnerChangedSignal, (ObjectPath, GVariantRef)>(
                Some(K_PORTAL_BUS_NAME),
                portal_object_path(),
                Rc::new(move |args| {
                    if let Some(this) = weak.upgrade() {
                        ClipboardPortal::on_selection_owner_changed(&this, args);
                    }
                }),
            );
        let weak = Rc::downgrade(&state);
        let transfer = connection
            .signal_subscribe_spec::<SelectionTransferSignal, (ObjectPath, String, u32)>(
                Some(K_PORTAL_BUS_NAME),
                portal_object_path(),
                Rc::new(move |args| {
                    if let Some(this) = weak.upgrade() {
                        ClipboardPortal::on_selection_transfer(&this, args);
                    }
                }),
            );
        {
            let mut this = state.borrow_mut();
            this.selection_owner_changed_signal = Some(owner_changed);
            this.selection_transfer_signal = Some(transfer);
        }
        Self { state }
    }

    /// `InjectClipboardEvent`: takes the client's text as the clipboard.
    pub fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
        ClipboardPortal::inject_clipboard_event_shared(&self.state, event);
    }

    /// `GetWeakPtr`.
    fn get_weak_ptr(&self) -> Weak<RefCell<State>> {
        Rc::downgrade(&self.state)
    }

    /// `SetClientProxy`: makes `proxy` the client that receives the host
    /// clipboard, and gives it the text that the host already has.
    fn set_client_proxy(this: &Shared, proxy: Weak<ClientSlot>) {
        let host_data = {
            let mut state = this.borrow_mut();
            state.client_proxy = Some(proxy.clone());
            state.host_clipboard_data.clone()
        };
        if let (Some(data), Some(slot)) = (host_data, proxy.upgrade()) {
            ClientProxy::deliver_host_clipboard_event(&slot, &text_event(data));
        }
    }

    /// `InjectClipboardEvent`, for the object that is shared with the client
    /// proxies.
    fn inject_clipboard_event_shared(this: &Shared, event: &ClipboardEvent) {
        if event.mime_type() != MIME_TYPE_TEXT_UTF8 {
            eprintln!(
                "Non UTF-8 clipboard type from client: {}",
                event.mime_type()
            );
            return;
        }

        ClipboardPortal::cancel_pending_read(this);
        let (connection, session_handle) = {
            let mut state = this.borrow_mut();
            state.clipboard_data = event.data().to_vec();
            state.host_clipboard_data = Some(event.data().to_vec());
            (state.dbus_connection.clone(), state.session_handle.clone())
        };

        // Claim ownership of the text mime-types. After this, the portal may
        // request the clipboard data via one or more SelectionTransfer signals.
        let mut builder = GVariantDictBuilder::new();
        let options = match builder
            .add("mime_types", &TEXT_MIME_TYPES)
            .and_then(|builder| builder.build())
        {
            Ok(options) => options,
            Err(error) => {
                eprintln!("SetSelection failed: {error}");
                return;
            }
        };
        let Some(path) = portal_object_path() else {
            return;
        };
        connection.call_method::<SetSelectionCall, _, ()>(
            Some(K_PORTAL_BUS_NAME),
            path,
            &(session_handle, options),
            Box::new(|result: Result<(), Loggable>| {
                if let Err(error) = result {
                    eprintln!("SetSelection failed: {error}");
                }
            }),
            CallOptions::default(),
        );
    }

    /// `CancelPendingRead`: drops the host text that is being read, and any
    /// read that is in progress. Its callbacks will not run.
    fn cancel_pending_read(this: &Shared) {
        let reader = {
            let mut state = this.borrow_mut();
            state.host_clipboard_data = None;
            state.read_epoch += 1;
            state.fd_string_reader.take()
        };
        drop(reader);
    }

    /// `OnSelectionOwnerChanged`: if another owner has text, starts reading it.
    fn on_selection_owner_changed(this: &Shared, args: (ObjectPath, GVariantRef)) {
        let (session_handle, options) = args;
        if session_handle != this.borrow().session_handle {
            return;
        }

        eprintln!("Received SelectionOwnerChanged signal.");

        if read_gvariant_dict_value::<bool>(&options, "session_is_owner").unwrap_or(false) {
            // The selection is now owned by this D-Bus caller (a recent
            // SetSelection call succeeded). SelectionRead should only be used
            // to request the data from a different owner.
            eprintln!("Ignoring event, session is already owner.");
            return;
        }

        ClipboardPortal::cancel_pending_read(this);

        let Some(boxed_mime_types) = options.look_up(&"mime_types") else {
            return;
        };
        let mime_types: Vec<String> = match boxed_mime_types.into_value::<Boxed<Vec<String>>>() {
            Ok(boxed) => boxed.value,
            Err(_) => {
                // Fallback in case a backend wraps the string array in a tuple
                // "(as)".
                let mut mime_types: Vec<String> = Vec::new();
                if let Err(error) = boxed_mime_types.try_destructure((&mut mime_types,)) {
                    eprintln!("Failed to read mime_types from SelectionOwnerChanged: {error}");
                    return;
                }
                mime_types
            }
        };

        for mime_type in TEXT_MIME_TYPES {
            if mime_types.iter().any(|offered| offered == mime_type) {
                ClipboardPortal::selection_read(this, mime_type);
                return;
            }
        }
    }

    /// `OnSelectionTransfer`: the portal asks for the clipboard data of a
    /// serial.
    fn on_selection_transfer(this: &Shared, args: (ObjectPath, String, u32)) {
        let (session_handle, mime_type, serial) = args;
        if session_handle != this.borrow().session_handle {
            return;
        }

        eprintln!("Got SelectionTransfer signal with mime-type: {mime_type}");

        let in_progress = this.borrow().fd_string_writers.contains_key(&serial);
        if in_progress {
            eprintln!("Transfer already in progress for serial: {serial}");
            return;
        }

        if !TEXT_MIME_TYPES.contains(&mime_type.as_str()) {
            // SelectionTransfer request should be for a mime-type claimed by
            // SetSelection.
            eprintln!("Unexpected mime-type requested: {mime_type}");
            ClipboardPortal::selection_write_done(this, serial, false);
            return;
        }

        ClipboardPortal::selection_write(this, serial);
    }

    /// `SelectionRead`: asks the portal for the data of `mime_type`.
    fn selection_read(this: &Shared, mime_type: &str) {
        let (connection, session_handle, environment, epoch) = {
            let state = this.borrow();
            (
                state.dbus_connection.clone(),
                state.session_handle.clone(),
                state.environment.clone(),
                state.read_epoch,
            )
        };
        let Some(path) = portal_object_path() else {
            return;
        };
        let weak = Rc::downgrade(this);
        connection.call_method_returning_fds::<SelectionReadCall, _, GVariantRef>(
            Some(K_PORTAL_BUS_NAME),
            path,
            &(session_handle, mime_type),
            Box::new(move |result| {
                if let Some(this) = weak.upgrade() {
                    let current = this.borrow().read_epoch == epoch;
                    if current {
                        ClipboardPortal::on_selection_read_reply(&this, &*environment, result);
                    }
                }
            }),
            CallOptions::default(),
        );
    }

    /// `OnSelectionReadReply`: reads the data from the descriptor that the
    /// reply names.
    fn on_selection_read_reply(
        this: &Shared,
        environment: &dyn ClipboardEnvironment,
        result: Result<(GVariantRef, UnixFdList), Loggable>,
    ) {
        let (reply, dbus_fds) = match result {
            Ok(reply) => reply,
            Err(error) => {
                eprintln!("SelectionRead failed: {error}");
                return;
            }
        };
        let handle = match environment.read_handle_reply(&reply) {
            Ok(handle) => handle,
            Err(error) => {
                eprintln!("SelectionRead failed: {error}");
                return;
            }
        };
        let mut fd_list = GDBusFdList::steal_from_gunix_fd_list(dbus_fds).make_sparse();
        let Some(read_fd) = fd_list.extract(handle) else {
            eprintln!("Failed to get FD for SelectionRead.");
            return;
        };

        let (epoch, weak) = (this.borrow().read_epoch, Rc::downgrade(this));
        let reader = FdStringReader::read_from_pipe(
            read_fd,
            Box::new(move |result| {
                if let Some(this) = weak.upgrade() {
                    let current = this.borrow().read_epoch == epoch;
                    if current {
                        ClipboardPortal::on_selection_data_read(&this, result);
                    }
                }
            }),
            environment,
        );
        let previous = this.borrow_mut().fd_string_reader.replace(reader);
        drop(previous);
    }

    /// `OnSelectionDataRead`: keeps the host text and gives it to the client.
    fn on_selection_data_read(this: &Shared, result: Result<Vec<u8>, Loggable>) {
        // Close the FD.
        let previous = this.borrow_mut().fd_string_reader.take();
        drop(previous);
        match result {
            Ok(data) => {
                eprintln!("Got clipboard data of size: {}", data.len());
                let proxy = {
                    let mut state = this.borrow_mut();
                    state.host_clipboard_data = Some(data.clone());
                    state.client_proxy.clone()
                };
                if let Some(slot) = proxy.and_then(|proxy| proxy.upgrade()) {
                    ClientProxy::deliver_host_clipboard_event(&slot, &text_event(data));
                }
            }
            Err(error) => eprintln!("Failed to read clipboard data: {error}"),
        }
    }

    /// `SelectionWrite`: asks the portal for a descriptor to write `serial`.
    fn selection_write(this: &Shared, serial: u32) {
        let (connection, session_handle, environment) = {
            let mut state = this.borrow_mut();
            state.fd_string_writers.entry(serial).or_insert(None);
            (
                state.dbus_connection.clone(),
                state.session_handle.clone(),
                state.environment.clone(),
            )
        };
        let Some(path) = portal_object_path() else {
            return;
        };
        let weak = Rc::downgrade(this);
        connection.call_method_returning_fds::<SelectionWriteCall, _, GVariantRef>(
            Some(K_PORTAL_BUS_NAME),
            path,
            &(session_handle, serial),
            Box::new(move |result| {
                if let Some(this) = weak.upgrade() {
                    ClipboardPortal::on_selection_write_reply(&this, serial, &*environment, result);
                }
            }),
            CallOptions::default(),
        );
    }

    /// `OnSelectionWriteReply`: writes the clipboard data to the descriptor.
    fn on_selection_write_reply(
        this: &Shared,
        serial: u32,
        environment: &dyn ClipboardEnvironment,
        result: Result<(GVariantRef, UnixFdList), Loggable>,
    ) {
        let (reply, dbus_fds) = match result {
            Ok(reply) => reply,
            Err(error) => {
                eprintln!("SelectionWrite failed: {error}");
                ClipboardPortal::selection_write_done(this, serial, false);
                return;
            }
        };
        let handle = match environment.read_handle_reply(&reply) {
            Ok(handle) => handle,
            Err(error) => {
                eprintln!("SelectionWrite failed: {error}");
                ClipboardPortal::selection_write_done(this, serial, false);
                return;
            }
        };
        let mut fd_list = GDBusFdList::steal_from_gunix_fd_list(dbus_fds).make_sparse();
        let Some(write_fd) = fd_list.extract(handle) else {
            eprintln!("Failed to get FD for SelectionWrite.");
            ClipboardPortal::selection_write_done(this, serial, false);
            return;
        };

        let data = this.borrow().clipboard_data.clone();
        let weak = Rc::downgrade(this);
        let writer = FdStringWriter::write(
            environment,
            data,
            write_fd,
            Box::new(move |result| {
                if let Some(this) = weak.upgrade() {
                    ClipboardPortal::on_selection_data_written(&this, serial, result);
                }
            }),
        );
        let previous = this
            .borrow_mut()
            .fd_string_writers
            .insert(serial, Some(writer));
        drop(previous);
    }

    /// `OnSelectionDataWritten`: reports the result of the write.
    fn on_selection_data_written(this: &Shared, serial: u32, result: Result<(), Loggable>) {
        let success = result.is_ok();
        if let Err(error) = &result {
            eprintln!("Failed to write clipboard data: {error}");
        }
        ClipboardPortal::selection_write_done(this, serial, success);
    }

    /// `SelectionWriteDone`: closes the descriptor of `serial`, and tells the
    /// portal whether the write succeeded.
    fn selection_write_done(this: &Shared, serial: u32, success: bool) {
        let (writer, connection, session_handle) = {
            let mut state = this.borrow_mut();
            let writer = state.fd_string_writers.remove(&serial);
            (
                writer,
                state.dbus_connection.clone(),
                state.session_handle.clone(),
            )
        };
        // Close the FD (if any) before notifying the portal.
        drop(writer);
        let Some(path) = portal_object_path() else {
            return;
        };
        connection.call_method::<SelectionWriteDoneCall, _, ()>(
            Some(K_PORTAL_BUS_NAME),
            path,
            &(session_handle, serial, success),
            Box::new(|result: Result<(), Loggable>| {
                if let Err(error) = result {
                    eprintln!("SelectionWriteDone returned error: {error}");
                }
            }),
            CallOptions::default(),
        );
    }
}

impl Drop for ClipboardPortal {
    /// The destructor: reports every transfer that is still open as failed.
    fn drop(&mut self) {
        let serials: Vec<u32> = self
            .state
            .borrow()
            .fd_string_writers
            .keys()
            .copied()
            .collect();
        for serial in serials {
            ClipboardPortal::selection_write_done(&self.state, serial, false);
        }
    }
}

impl Clipboard for ClientProxy {
    /// `Start`: stores the client's stub and makes this proxy the one that
    /// receives the host clipboard.
    fn start(&mut self, client_clipboard: Box<dyn ClipboardStub>) {
        let previous = self.client_clipboard.borrow_mut().replace(client_clipboard);
        drop(previous);
        if let Some(clipboard_portal) = self.clipboard_portal.upgrade() {
            ClipboardPortal::set_client_proxy(
                &clipboard_portal,
                Rc::downgrade(&self.client_clipboard),
            );
        }
    }

    /// `InjectClipboardEvent`: forwards the client's text to the portal.
    fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
        if let Some(clipboard_portal) = self.clipboard_portal.upgrade() {
            ClipboardPortal::inject_clipboard_event_shared(&clipboard_portal, event);
        }
    }
}

impl ClientProxy {
    /// `DeliverHostClipboardEvent`: passes the host text to the client stub in
    /// `client_clipboard`.
    fn deliver_host_clipboard_event(client_clipboard: &ClientSlot, event: &ClipboardEvent) {
        deliver_to_client(client_clipboard, event);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::os::fd::{OwnedFd, RawFd};
    use std::rc::Rc;

    use chromium_proto::remoting::proto::event::ClipboardEvent;
    use remoting_base_s1::loggable::Loggable;
    use remoting_base_s2::protocol::clipboard_stub::ClipboardStub;
    use remoting_host_s15::linux::gdbus_fd_list::Handle;
    use remoting_host_s4::linux::gvariant_ref::{GVariantRef, ObjectPath};
    use remoting_host_s5::linux::fd_string_reader::FileDescriptorWatcher as ReaderWatcher;
    use remoting_host_s7::linux::fd_string_writer::{
        FileDescriptorController, FileDescriptorWatcher as WriterWatcher,
    };
    use remoting_host_s9::linux::gdbus_connection_ref::GDBusConnectionRef;

    use super::super::clipboard_gnome::{text_event, ClientSlot, ClipboardEnvironment};
    use super::{ClientProxy, ClipboardPortal};

    /// A client stub that records the events it receives.
    #[derive(Clone, Default)]
    struct RecordingStub {
        events: Rc<RefCell<Vec<ClipboardEvent>>>,
    }

    impl ClipboardStub for RecordingStub {
        fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
            self.events.borrow_mut().push(event.clone());
        }
    }

    /// No descriptor is ever readable or writable in these tests, and no
    /// reply is read, since the tests make no D-Bus call that completes.
    struct NoDescriptors;

    impl ReaderWatcher for NoDescriptors {
        fn watch_readable(
            &self,
            _fd: &OwnedFd,
            _on_readable: Box<dyn Fn()>,
        ) -> Box<dyn std::any::Any> {
            Box::new(NoController)
        }
    }

    /// The watch of a descriptor, which is never called here.
    struct NoController;

    impl FileDescriptorController for NoController {}

    impl WriterWatcher for NoDescriptors {
        fn watch_writable(
            &self,
            _fd: RawFd,
            _callback: Box<dyn FnMut()>,
        ) -> Box<dyn FileDescriptorController> {
            Box::new(NoController)
        }
    }

    impl ClipboardEnvironment for NoDescriptors {
        fn read_handle_reply(&self, _reply: &GVariantRef) -> Result<Handle, Loggable> {
            Err(Loggable::new(
                remoting_base_s1::from_here!(),
                "No reply is read in this test".to_string(),
            ))
        }
    }

    fn text(data: &[u8]) -> ClipboardEvent {
        text_event(data.to_vec())
    }

    #[test]
    fn text_event_has_the_utf8_mime_type_and_the_data() {
        let event = text(b"abc");
        assert_eq!(event.mime_type(), "text/plain; charset=UTF-8");
        assert_eq!(event.data(), b"abc");
    }

    #[test]
    fn client_proxy_without_portal_does_nothing() {
        let stub = RecordingStub::default();
        let mut proxy = ClipboardPortal::create_client_proxy(None);
        proxy.start(Box::new(stub.clone()));
        proxy.inject_clipboard_event(&text(b"clip"));
        // The C++ proxy without a portal forwards nothing.
        assert!(stub.events.borrow().is_empty());
    }

    #[test]
    fn deliver_host_clipboard_event_reaches_the_stub_in_the_slot() {
        let stub = RecordingStub::default();
        let slot: ClientSlot = RefCell::new(Some(Box::new(stub.clone())));
        ClientProxy::deliver_host_clipboard_event(&slot, &text(b"host"));
        assert_eq!(stub.events.borrow().as_slice(), &[text(b"host")]);
    }

    #[test]
    fn deliver_host_clipboard_event_without_a_stub_does_nothing() {
        let slot: ClientSlot = RefCell::new(None);
        // No stub to receive it: nothing happens, and the slot stays empty.
        ClientProxy::deliver_host_clipboard_event(&slot, &text(b"host"));
        assert!(slot.borrow().is_none());
    }

    #[test]
    fn proxy_of_a_portal_gets_no_text_before_the_host_has_some() {
        let portal = ClipboardPortal::new(
            GDBusConnectionRef::default(),
            ObjectPath::default(),
            Rc::new(NoDescriptors),
        );
        let stub = RecordingStub::default();
        let mut proxy = ClipboardPortal::create_client_proxy(Some(&portal));
        proxy.start(Box::new(stub.clone()));
        // The host has no text yet, so the stub gets nothing.
        assert!(stub.events.borrow().is_empty());

        // A non-text event is refused before any D-Bus call.
        let mut image = text(b"not text");
        image.mime_type = Some("image/png".to_string());
        proxy.inject_clipboard_event(&image);
        assert!(stub.events.borrow().is_empty());
    }
}
