// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/clipboard_gnome.h` and `.cc`.
//!
//! The class uses the clipboard methods of GNOME's D-Bus RemoteDesktop
//! session. The D-Bus calls, the signals and the file-descriptor readers and
//! writers are the classes of other crates. The descriptor watching and the
//! reading of `h` values of replies are the caller's, through
//! [`ClipboardEnvironment`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::event::ClipboardEvent;
use remoting_base_s1::constants::{MIME_TYPE_TEXT_UTF8, TEXT_MIME_TYPES};
use remoting_base_s1::loggable::Loggable;
use remoting_base_s2::protocol::clipboard_stub::ClipboardStub;
use remoting_host_s15::linux::gdbus_fd_list::{GDBusFdList, Handle};
use remoting_host_s2::clipboard::Clipboard;
use remoting_host_s4::linux::gvariant_ref::{
    Boxed, DictEntry, GVariantRef, ObjectPath, ObjectPathCStr,
};
use remoting_host_s5::linux::fd_string_reader::{
    FdStringReader, FileDescriptorWatcher as ReaderWatcher,
};
use remoting_host_s7::linux::dbus_interfaces::org_gnome_mutter_remote_desktop::session as gnome;
use remoting_host_s7::linux::fd_string_writer::{
    FdStringWriter, FileDescriptorWatcher as WriterWatcher,
};
use remoting_host_s9::linux::gdbus_connection_ref::{
    CallOptions, GDBusConnectionRef, GDBusFdList as UnixFdList, MethodSpec, SignalSpec,
    SignalSubscription,
};

/// `kRemoteDesktopBusName`.
pub const REMOTE_DESKTOP_BUS_NAME: &str = "org.gnome.Mutter.RemoteDesktop";

/// What the Linux clipboards need from the process besides D-Bus: watching a
/// file descriptor for reading and for writing, and reading the `h` of a
/// reply. The `h` type is not in the GVariant port yet, so the caller reads it.
pub trait ClipboardEnvironment: ReaderWatcher + WriterWatcher {
    /// Reads the reply of a call that returns one descriptor, `(h)`. The
    /// handle is the index of the descriptor in the list that comes with the
    /// reply. Returns an error if the reply does not have that shape.
    fn read_handle_reply(&self, reply: &GVariantRef) -> Result<Handle, Loggable>;
}

/// Builds a text event with the UTF-8 mime type and `data`.
pub(crate) fn text_event(data: Vec<u8>) -> ClipboardEvent {
    ClipboardEvent {
        mime_type: Some(MIME_TYPE_TEXT_UTF8.to_string()),
        data: Some(data),
        ..Default::default()
    }
}

/// The client's clipboard stub. The C++ `std::unique_ptr` is an `Option`.
pub(crate) type ClientSlot = RefCell<Option<Box<dyn ClipboardStub>>>;

/// Passes `event` to the stub in `slot`, if there is one. The stub is taken
/// out of the slot while it runs, so that it may use the slot again.
pub(crate) fn deliver_to_client(slot: &ClientSlot, event: &ClipboardEvent) {
    let taken = slot.borrow_mut().take();
    if let Some(mut stub) = taken {
        stub.inject_clipboard_event(event);
        let mut current = slot.borrow_mut();
        if current.is_none() {
            *current = Some(stub);
        }
    }
}

/// The D-Bus methods of the session that this class calls.
macro_rules! method_spec {
    ($spec:ident, $generated:ty) => {
        pub(crate) struct $spec;

        impl MethodSpec for $spec {
            const INTERFACE_NAME: &'static str = <$generated>::INTERFACE_NAME;
            const METHOD_NAME: &'static str = <$generated>::METHOD_NAME;
            const IN_TYPE: &'static str = <$generated>::IN_TYPE;
            const OUT_TYPE: &'static str = <$generated>::OUT_TYPE;
        }
    };
}

/// The D-Bus signals of the session that this class observes.
macro_rules! signal_spec {
    ($spec:ident, $generated:ty) => {
        pub(crate) struct $spec;

        impl SignalSpec for $spec {
            const INTERFACE_NAME: &'static str = <$generated>::INTERFACE_NAME;
            const SIGNAL_NAME: &'static str = <$generated>::SIGNAL_NAME;
            const TYPE: &'static str = <$generated>::TYPE;
        }
    };
}

pub(crate) use {method_spec, signal_spec};

method_spec!(EnableClipboardCall, gnome::EnableClipboard);
method_spec!(SetSelectionCall, gnome::SetSelection);
method_spec!(SelectionReadCall, gnome::SelectionRead);
method_spec!(SelectionWriteCall, gnome::SelectionWrite);
method_spec!(SelectionWriteDoneCall, gnome::SelectionWriteDone);
signal_spec!(SelectionOwnerChangedSignal, gnome::SelectionOwnerChanged);
signal_spec!(SelectionTransferSignal, gnome::SelectionTransfer);

/// The state that the D-Bus callbacks reach through a weak pointer, as the
/// C++ `WeakPtr<ClipboardGnome>` does.
pub(crate) struct State {
    client_clipboard: Rc<ClientSlot>,
    // Needed for making D-Bus calls on the RemoteDesktop session.
    dbus_connection: GDBusConnectionRef,
    session_path: ObjectPath,
    environment: Rc<dyn ClipboardEnvironment>,
    selection_owner_changed_signal: Option<Box<SignalSubscription>>,
    selection_transfer_signal: Option<Box<SignalSubscription>>,
    fd_string_reader: Option<Rc<RefCell<FdStringReader>>>,
    fd_string_writer: Option<FdStringWriter>,
    // The latest clipboard data injected by the client.
    clipboard_data: Vec<u8>,
    // Serial number for the current SelectionWrite process, if any.
    selection_write_serial: u32,
}

pub(crate) type Shared = Rc<RefCell<State>>;

/// Clipboard implementation that uses the clipboard APIs from GNOME's D-Bus
/// RemoteDesktop interface. These GNOME APIs only support a single
/// "clipboard" selection. The middle-click "primary" selection is not
/// supported.
pub struct ClipboardGnome {
    state: Shared,
}

impl ClipboardGnome {
    /// `ClipboardGnome(connection, session_path)`. `environment` watches the
    /// file descriptors of the transfers and reads the handles of replies.
    pub fn new(
        connection: GDBusConnectionRef,
        session_path: ObjectPath,
        environment: Rc<dyn ClipboardEnvironment>,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                client_clipboard: Rc::new(RefCell::new(None)),
                dbus_connection: connection,
                session_path,
                environment,
                selection_owner_changed_signal: None,
                selection_transfer_signal: None,
                fd_string_reader: None,
                fd_string_writer: None,
                clipboard_data: Vec::new(),
                selection_write_serial: 0,
            })),
        }
    }

    /// `OnSelectionOwnerChanged`: asks for the text, if another owner has it.
    fn on_selection_owner_changed(this: &Shared, args: (GVariantRef,)) {
        eprintln!("Received SelectionOwnerChanged signal.");
        let (options,) = args;

        if let Some(boxed_is_owner) = options.look_up(&"session-is-owner") {
            // "session-is-owner" is a variant holding a boolean.
            if boxed_is_owner
                .into_value::<Boxed<bool>>()
                .is_ok_and(|boxed| boxed.value)
            {
                // The selection is now owned by this D-Bus caller (a recent
                // SetSelection call succeeded). SelectionRead should only be
                // used to request the data from a different owner.
                eprintln!("Ignoring event, session is already owner.");
                return;
            }
        }

        let Some(boxed_mime_types) = options.look_up(&"mime-types") else {
            return;
        };
        // std::tie is needed here because mime-types has type "(as)", not "as".
        let mut mime_types: Vec<String> = Vec::new();
        if boxed_mime_types
            .try_destructure((&mut mime_types,))
            .is_err()
        {
            return;
        }
        for mime_type in TEXT_MIME_TYPES {
            if mime_types.iter().any(|offered| offered == mime_type) {
                ClipboardGnome::selection_read(this, mime_type);
                return;
            }
        }
    }

    /// `OnSelectionTransfer`: the owner of the selection asks for the text.
    fn on_selection_transfer(this: &Shared, args: (String, u32)) {
        let (mime_type, serial) = args;
        eprintln!("Got SelectionTransfer signal with mime-type: {mime_type}");

        if !TEXT_MIME_TYPES.contains(&mime_type.as_str()) {
            // SelectionTransfer request should be for a mime-type claimed by
            // SetSelection.
            eprintln!("Unexpected mime-type requested: {mime_type}");
            return;
        }

        ClipboardGnome::selection_write(this, serial);
    }

    /// `SelectionRead`: asks the session for the data of `mime_type`.
    fn selection_read(this: &Shared, mime_type: &str) {
        let (connection, environment, path) = {
            let state = this.borrow();
            (
                state.dbus_connection.clone(),
                state.environment.clone(),
                state.session_path.clone(),
            )
        };
        // The callbacks are given their own copy of the environment, so that
        // they do not need the state.
        let weak: Weak<RefCell<State>> = Rc::downgrade(this);
        connection.call_method_returning_fds::<SelectionReadCall, _, GVariantRef>(
            Some(REMOTE_DESKTOP_BUS_NAME),
            ObjectPathCStr::from(&path),
            &(mime_type,),
            Box::new(move |result| {
                if let Some(this) = weak.upgrade() {
                    ClipboardGnome::on_selection_read_reply(&this, &*environment, result);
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

        let weak = Rc::downgrade(this);
        let reader = FdStringReader::read_from_pipe(
            read_fd,
            Box::new(move |result| {
                if let Some(this) = weak.upgrade() {
                    ClipboardGnome::on_selection_data_read(&this, result);
                }
            }),
            environment,
        );
        let previous = this.borrow_mut().fd_string_reader.replace(reader);
        drop(previous);
    }

    /// `OnSelectionDataRead`: passes the data that was read to the client.
    fn on_selection_data_read(this: &Shared, result: Result<Vec<u8>, Loggable>) {
        // Close the FD.
        let previous = this.borrow_mut().fd_string_reader.take();
        drop(previous);
        match result {
            Ok(data) => {
                eprintln!("Got clipboard data of size: {}", data.len());
                let slot = this.borrow().client_clipboard.clone();
                deliver_to_client(&slot, &text_event(data));
            }
            Err(error) => eprintln!("Failed to read clipboard data: {error}"),
        }
    }

    /// `SelectionWrite`: asks the session for a descriptor to write `serial`.
    fn selection_write(this: &Shared, serial: u32) {
        let (connection, path) = {
            let mut state = this.borrow_mut();
            state.selection_write_serial = serial;
            (state.dbus_connection.clone(), state.session_path.clone())
        };
        let weak = Rc::downgrade(this);
        connection.call_method_returning_fds::<SelectionWriteCall, _, GVariantRef>(
            Some(REMOTE_DESKTOP_BUS_NAME),
            ObjectPathCStr::from(&path),
            &(serial,),
            Box::new(move |result| {
                if let Some(this) = weak.upgrade() {
                    let environment = this.borrow().environment.clone();
                    ClipboardGnome::on_selection_write_reply(&this, &*environment, result);
                }
            }),
            CallOptions::default(),
        );
    }

    /// `OnSelectionWriteReply`: writes the clipboard data to the descriptor.
    fn on_selection_write_reply(
        this: &Shared,
        environment: &dyn ClipboardEnvironment,
        result: Result<(GVariantRef, UnixFdList), Loggable>,
    ) {
        let (reply, dbus_fds) = match result {
            Ok(reply) => reply,
            Err(error) => {
                eprintln!("SelectionWrite failed: {error}");
                return;
            }
        };
        let handle = match environment.read_handle_reply(&reply) {
            Ok(handle) => handle,
            Err(error) => {
                eprintln!("SelectionWrite failed: {error}");
                return;
            }
        };
        let mut fd_list = GDBusFdList::steal_from_gunix_fd_list(dbus_fds).make_sparse();
        let Some(write_fd) = fd_list.extract(handle) else {
            eprintln!("Failed to get FD for SelectionWrite.");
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
                    ClipboardGnome::on_selection_data_written(&this, result);
                }
            }),
        );
        let previous = this.borrow_mut().fd_string_writer.replace(writer);
        drop(previous);
    }

    /// `OnSelectionDataWritten`: reports the result to the session.
    fn on_selection_data_written(this: &Shared, result: Result<(), Loggable>) {
        // Close the FD.
        let previous = this.borrow_mut().fd_string_writer.take();
        drop(previous);
        let success = result.is_ok();
        if let Err(error) = &result {
            eprintln!("Failed to write clipboard data: {error}");
        }

        let (connection, path, serial) = {
            let state = this.borrow();
            (
                state.dbus_connection.clone(),
                state.session_path.clone(),
                state.selection_write_serial,
            )
        };
        connection.call_method::<SelectionWriteDoneCall, _, ()>(
            Some(REMOTE_DESKTOP_BUS_NAME),
            ObjectPathCStr::from(&path),
            &(serial, success),
            Box::new(|result: Result<(), Loggable>| {
                if let Err(error) = result {
                    eprintln!("SelectionWriteDone returned error: {error}");
                }
            }),
            CallOptions::default(),
        );
    }
}

impl Clipboard for ClipboardGnome {
    /// `Start`: stores the client's stub, subscribes to the signals and
    /// enables the clipboard on the session.
    fn start(&mut self, client_clipboard: Box<dyn ClipboardStub>) {
        let this = &self.state;
        let slot = this.borrow().client_clipboard.clone();
        let previous = slot.borrow_mut().replace(client_clipboard);
        drop(previous);

        let (connection, path) = {
            let state = this.borrow();
            (state.dbus_connection.clone(), state.session_path.clone())
        };

        let weak = Rc::downgrade(this);
        let owner_changed = connection
            .signal_subscribe_spec::<SelectionOwnerChangedSignal, (GVariantRef,)>(
                Some(REMOTE_DESKTOP_BUS_NAME),
                Some(ObjectPathCStr::from(&path)),
                Rc::new(move |args| {
                    if let Some(this) = weak.upgrade() {
                        ClipboardGnome::on_selection_owner_changed(&this, args);
                    }
                }),
            );
        let weak = Rc::downgrade(this);
        let transfer = connection.signal_subscribe_spec::<SelectionTransferSignal, (String, u32)>(
            Some(REMOTE_DESKTOP_BUS_NAME),
            Some(ObjectPathCStr::from(&path)),
            Rc::new(move |args| {
                if let Some(this) = weak.upgrade() {
                    ClipboardGnome::on_selection_transfer(&this, args);
                }
            }),
        );
        {
            let mut state = this.borrow_mut();
            state.selection_owner_changed_signal = Some(owner_changed);
            state.selection_transfer_signal = Some(transfer);
        }

        connection.call_method::<EnableClipboardCall, _, ()>(
            Some(REMOTE_DESKTOP_BUS_NAME),
            ObjectPathCStr::from(&path),
            // The C++ argument is an empty `a{sv}`.
            &(Vec::<DictEntry<String, Boxed<GVariantRef>>>::new(),),
            Box::new(|result: Result<(), Loggable>| {
                if let Err(error) = result {
                    eprintln!("EnableClipboard failed: {error}");
                }
            }),
            CallOptions::default(),
        );
    }

    /// `InjectClipboardEvent`: keeps the client's text, claims the selection
    /// for it, and lets the session ask for the data later.
    fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
        if event.mime_type() != MIME_TYPE_TEXT_UTF8 {
            eprintln!(
                "Non UTF-8 clipboard type from client: {}",
                event.mime_type()
            );
            return;
        }

        let this = &self.state;
        this.borrow_mut().clipboard_data = event.data().to_vec();

        // Claim ownership of the text mime-types. After this, GNOME may request
        // the clipboard data via one or more SelectionTransfer signals.

        // The variant type here is inconsistent with what GNOME returns in the
        // SelectionOwnerChanged signal. Here it must be "as", not "(as)".
        let (connection, path) = {
            let state = this.borrow();
            (state.dbus_connection.clone(), state.session_path.clone())
        };
        let mime_types = Boxed {
            value: &TEXT_MIME_TYPES,
        };
        let options = vec![DictEntry {
            key: "mime-types",
            value: mime_types,
        }];
        connection.call_method::<SetSelectionCall, _, ()>(
            Some(REMOTE_DESKTOP_BUS_NAME),
            ObjectPathCStr::from(&path),
            &(options,),
            Box::new(|result: Result<(), Loggable>| {
                if let Err(error) = result {
                    eprintln!("SetSelection failed: {error}");
                }
            }),
            CallOptions::default(),
        );
    }
}
