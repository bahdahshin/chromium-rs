// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/media_transfer_protocol/media_transfer_protocol_daemon_client.h`
//! and `media_transfer_protocol_daemon_client.cc`.
//!
//! The client makes the D-Bus calls of the MTP daemon (mtpd) and turns the
//! replies into mojom values. The names of the service, interface, methods,
//! signals and modes are not in the source tree, since they come from the
//! `cros_system_api` headers. The caller supplies them as [`MtpdNames`].
//! The protocol buffer messages of the daemon are not in the source tree
//! either, so they are read by the caller through [`MtpProtoDecoder`].

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_mojom::services::device::public::mojom::mtp_file_entry::{
    MtpFileEntry, MtpFileEntry_FileType,
};
use chromium_mojom::services::device::public::mojom::mtp_storage_info::MtpStorageInfo;
use dbus_s1::message::{MessageReader, MessageWriter, MethodCall, Response, Signal};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;

/// The D-Bus names of the MTP daemon, which the C++ code takes from
/// `third_party/cros_system_api/dbus/service_constants.h`. The caller fills
/// them in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MtpdNames {
    pub service_name: String,
    pub service_path: String,
    pub interface: String,
    pub enumerate_storages: String,
    pub get_storage_info: String,
    pub get_storage_info_from_device: String,
    pub open_storage: String,
    pub close_storage: String,
    pub create_directory: String,
    pub read_directory_entry_ids: String,
    pub get_file_info: String,
    pub read_file_chunk: String,
    pub rename_object: String,
    pub request_copy_file_from_local: String,
    pub delete_object: String,
    /// The mode that `open_storage` takes for read-only access.
    pub read_only_mode: String,
    /// The mode that `open_storage` takes for read and write access.
    pub read_write_mode: String,
    pub copy_file_from_local_completed: String,
    pub mtp_storage_attached: String,
    pub mtp_storage_detached: String,
}

/// The fields of the `MtpStorageInfo` protocol buffer message, with the types
/// of the mojom struct.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MtpStorageInfoMessage {
    pub storage_name: String,
    pub vendor: String,
    pub vendor_id: u32,
    pub product: String,
    pub product_id: u32,
    pub device_flags: u32,
    pub storage_type: u32,
    pub filesystem_type: u32,
    pub access_capability: u32,
    pub max_capacity: u64,
    pub free_space_in_bytes: u64,
    pub free_space_in_objects: u64,
    pub storage_description: String,
    pub volume_identifier: String,
    pub serial_number: String,
}

/// The fields of one `MtpFileEntry` protocol buffer message. `file_type` is
/// the number of the enum value, as the message stores it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MtpFileEntryMessage {
    pub item_id: u32,
    pub parent_id: u32,
    pub file_name: String,
    pub file_size: u64,
    pub modification_time: i64,
    pub file_type: i32,
}

/// Reads the protocol buffer messages that the MTP daemon sends. The wire
/// format of the messages is not in this crate. Each method returns `None` if
/// the bytes do not parse.
pub trait MtpProtoDecoder {
    /// Parses a serialized `MtpStorageInfo` message.
    fn parse_storage_info(&self, bytes: &[u8]) -> Option<MtpStorageInfoMessage>;

    /// Parses a serialized `MtpFileEntries` message, and returns its entries
    /// in order.
    fn parse_file_entries(&self, bytes: &[u8]) -> Option<Vec<MtpFileEntryMessage>>;
}

/// A callback to be called when a D-Bus method call fails.
pub type ErrorCallback = Box<dyn FnOnce()>;

/// A callback to handle the result of EnumerateStorages. The argument is the
/// enumerated storage names.
pub type EnumerateStoragesCallback = Box<dyn FnOnce(&[String])>;

/// A callback to handle the result of GetStorageInfo. The argument is the
/// information about the specified storage.
pub type GetStorageInfoCallback = Box<dyn FnOnce(&MtpStorageInfo)>;

/// A callback to handle the result of OpenStorage. The argument is the
/// returned handle.
pub type OpenStorageCallback = Box<dyn FnOnce(&str)>;

/// A callback to handle the result of CloseStorage.
pub type CloseStorageCallback = Box<dyn FnOnce()>;

/// A callback to handle the result of CreateDirectory.
pub type CreateDirectoryCallback = Box<dyn FnOnce()>;

/// A callback to handle the result of ReadDirectoryEntryIds. The argument is
/// a vector of file ids.
pub type ReadDirectoryEntryIdsCallback = Box<dyn FnOnce(&[u32])>;

/// A callback to handle the result of GetFileInfo. The argument is a vector of
/// file entries.
pub type GetFileInfoCallback = Box<dyn FnOnce(&[MtpFileEntry])>;

/// A callback to handle the result of ReadFileChunk. The argument is the file
/// data, which is not necessarily UTF-8.
pub type ReadFileCallback = Box<dyn FnOnce(&[u8])>;

/// A callback to handle the result of RenameObject.
pub type RenameObjectCallback = Box<dyn FnOnce()>;

/// A callback to handle the result of RequestCopyFileFromLocal.
pub type CopyFileFromLocalCallback = Box<dyn FnOnce()>;

/// A callback to handle the result of DeleteObject.
pub type DeleteObjectCallback = Box<dyn FnOnce()>;

/// A callback to handle storage attach and detach events. The first argument
/// is true for attach, false for detach. The second argument is the storage
/// name.
pub type MtpStorageEventHandler = Rc<dyn Fn(bool, &str)>;

/// A class to make the actual D-Bus calls for the mtpd service. This trait
/// only makes calls; result and error handling is done by callbacks.
pub trait MediaTransferProtocolDaemonClient {
    /// Calls EnumerateStorages. `callback` is called after the method call
    /// succeeds, otherwise `error_callback` is called.
    fn enumerate_storages(
        &self,
        callback: EnumerateStoragesCallback,
        error_callback: ErrorCallback,
    );

    /// Calls GetStorageInfo. `callback` is called after the method call
    /// succeeds, otherwise `error_callback` is called.
    fn get_storage_info(
        &self,
        storage_name: &str,
        callback: GetStorageInfoCallback,
        error_callback: ErrorCallback,
    );

    /// Calls GetStorageInfoFromDevice. `callback` is called after the method
    /// call succeeds, otherwise `error_callback` is called.
    fn get_storage_info_from_device(
        &self,
        storage_name: &str,
        callback: GetStorageInfoCallback,
        error_callback: ErrorCallback,
    );

    /// Calls OpenStorage. `callback` is called after the method call succeeds,
    /// otherwise `error_callback` is called. OpenStorage returns a handle in
    /// `callback`. `mode` must be the read-only or the read-write mode name.
    fn open_storage(
        &self,
        storage_name: &str,
        mode: &str,
        callback: OpenStorageCallback,
        error_callback: ErrorCallback,
    );

    /// Calls CloseStorage. `handle` comes from an `OpenStorageCallback`.
    fn close_storage(
        &self,
        handle: &str,
        callback: CloseStorageCallback,
        error_callback: ErrorCallback,
    );

    /// Calls CreateDirectory. `parent_id` is the id of the parent directory,
    /// and `directory_name` is the name of the new directory.
    fn create_directory(
        &self,
        handle: &str,
        parent_id: u32,
        directory_name: &str,
        callback: CreateDirectoryCallback,
        error_callback: ErrorCallback,
    );

    /// Calls ReadDirectoryEntryIds. `file_id` is an MTP-device specific id for
    /// a file.
    fn read_directory_entry_ids(
        &self,
        handle: &str,
        file_id: u32,
        callback: ReadDirectoryEntryIdsCallback,
        error_callback: ErrorCallback,
    );

    /// Calls GetFileInfo. `file_ids` is a list of MTP-device specific file ids.
    fn get_file_info(
        &self,
        handle: &str,
        file_ids: &[u32],
        callback: GetFileInfoCallback,
        error_callback: ErrorCallback,
    );

    /// Calls ReadFileChunk. `bytes_to_read` cannot exceed 1 MiB.
    fn read_file_chunk(
        &self,
        handle: &str,
        file_id: u32,
        offset: u32,
        bytes_to_read: u32,
        callback: ReadFileCallback,
        error_callback: ErrorCallback,
    );

    /// Calls RenameObject. `object_id` is the id of the object to be renamed,
    /// and `new_name` is its new name.
    fn rename_object(
        &self,
        handle: &str,
        object_id: u32,
        new_name: &str,
        callback: RenameObjectCallback,
        error_callback: ErrorCallback,
    );

    /// Calls RequestCopyFileFromLocal, which schedules a file copy in the
    /// daemon. `callback` is called after the copy succeeds. Otherwise
    /// `error_callback` is called. `source_file_descriptor` is a file
    /// descriptor of the source file, `parent_id` is the object id of the
    /// target directory, and `file_name` is the name of the target file.
    fn request_copy_file_from_local(
        &self,
        handle: &str,
        source_file_descriptor: i32,
        parent_id: u32,
        file_name: &str,
        callback: CopyFileFromLocalCallback,
        error_callback: ErrorCallback,
    );

    /// Calls DeleteObject. `object_id` is the id of a file or directory that is
    /// deleted.
    fn delete_object(
        &self,
        handle: &str,
        object_id: u32,
        callback: DeleteObjectCallback,
        error_callback: ErrorCallback,
    );

    /// Registers the callback for events. Should only be called once. `handler`
    /// is called when a storage attach or detach signal is received.
    fn listen_for_changes(&self, handler: MtpStorageEventHandler);
}

/// Converts a `MtpFileEntry` message to the mojom struct. Returns `None` if the
/// file type is not a value of the mojom enum, since the mojom struct cannot
/// hold it.
fn mojo_file_entry_from_message(entry: &MtpFileEntryMessage) -> Option<MtpFileEntry> {
    Some(MtpFileEntry {
        item_id: entry.item_id,
        parent_id: entry.parent_id,
        file_name: entry.file_name.clone(),
        file_size: entry.file_size,
        modification_time: entry.modification_time,
        file_type: MtpFileEntry_FileType::from_i32(entry.file_type)?,
    })
}

fn mojo_storage_info_from_message(message: &MtpStorageInfoMessage) -> MtpStorageInfo {
    MtpStorageInfo {
        storage_name: message.storage_name.clone(),
        vendor: message.vendor.clone(),
        vendor_id: message.vendor_id,
        product: message.product.clone(),
        product_id: message.product_id,
        device_flags: message.device_flags,
        storage_type: message.storage_type,
        filesystem_type: message.filesystem_type,
        access_capability: message.access_capability,
        max_capacity: message.max_capacity,
        free_space_in_bytes: message.free_space_in_bytes,
        free_space_in_objects: message.free_space_in_objects,
        storage_description: message.storage_description.clone(),
        volume_identifier: message.volume_identifier.clone(),
        serial_number: message.serial_number.clone(),
    }
}

/// Helper to track the copying file from local requests.
#[derive(Default)]
struct CopyFileFromLocalHelper {
    // Request id of the current copying file request.
    current_request_id: Option<i32>,
    // Callbacks to be invoked when the current copying file request finishes.
    callback: Option<CopyFileFromLocalCallback>,
    error_callback: Option<ErrorCallback>,
}

/// The result of a completed copy: the callback to run, and the callback to
/// drop. Both are taken out of the helper, so that they run and drop outside
/// its borrow.
type CopyCompletion = (Option<Box<dyn FnOnce()>>, Option<Box<dyn FnOnce()>>);

impl CopyFileFromLocalHelper {
    /// Invoked when `RequestCopyFileFromLocal` is responded.
    ///
    /// # Panics
    ///
    /// Panics if another copy request is still in progress, as the C++ CHECK
    /// does.
    fn on_request_started(
        &mut self,
        request_id: i32,
        copy_file_callback: CopyFileFromLocalCallback,
        copy_file_error_callback: ErrorCallback,
    ) {
        assert!(
            self.current_request_id.is_none(),
            "a copy request is already in progress"
        );
        self.current_request_id = Some(request_id);
        assert!(self.callback.is_none(), "a copy callback is already set");
        self.callback = Some(copy_file_callback);
        assert!(
            self.error_callback.is_none(),
            "a copy error callback is already set"
        );
        self.error_callback = Some(copy_file_error_callback);
    }

    /// Invoked when the `CopyFileFromLocalCompleted` D-Bus signal is received.
    /// Returns the callback to run and the callback to drop, if a request is in
    /// progress. The request stays in progress until `finish_request` is
    /// called after the callback has run, as in the C++ code.
    fn on_request_copy_file_from_local_completed_signal(
        &mut self,
        request_id: Option<i32>,
        success: bool,
    ) -> CopyCompletion {
        // The C++ code logs an unexpected signal and returns.
        let Some(current) = self.current_request_id else {
            return (None, None);
        };
        if Some(current) != request_id || !success {
            // Failure: the success callback is dropped, the error callback runs.
            (self.error_callback.take(), self.callback.take())
        } else {
            // Success: the error callback is dropped, the success callback runs.
            (self.callback.take(), self.error_callback.take())
        }
    }

    /// Ends the current request. The caller runs it after the callback.
    fn finish_request(&mut self) {
        self.current_request_id = None;
    }
}

/// The state that the D-Bus callbacks of the client share. The callbacks hold a
/// `Weak` to it, so they do nothing once the client has been dropped.
struct Inner<T: Transport> {
    proxy: Rc<ObjectProxy<T>>,
    names: MtpdNames,
    decoder: Rc<dyn MtpProtoDecoder>,
    listen_for_changes_called: Cell<bool>,
    copy_file_helper: RefCell<CopyFileFromLocalHelper>,
}

/// The callback for a signal that only logs when the connection fails. The
/// C++ code logs the failure, which is not written here.
fn on_signal_connected(_interface: &str, _signal: &str, _succeeded: bool) {}

/// Handles the MTPStorageAttached and MTPStorageDetached signals.
fn on_mtp_storage_signal<T: Transport>(
    handler: &dyn Fn(bool, &str),
    is_attach: bool,
    signal: &Signal<T>,
) {
    let mut reader = MessageReader::new(Some(&**signal));
    let mut storage_name = String::new();
    if !reader.pop_string(&mut storage_name) {
        // The C++ code logs the invalid signal.
        return;
    }
    debug_assert!(!storage_name.is_empty());
    handler(is_attach, &storage_name);
}

impl<T: Transport> Inner<T> {
    fn method_call(&self, member: &str) -> MethodCall<T> {
        MethodCall::new(&self.names.interface, member)
    }

    fn connect_copy_file_completed_signal(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.proxy.connect_to_signal(
            &self.names.interface,
            &self.names.copy_file_from_local_completed,
            Rc::new(move |signal: &Signal<T>| {
                if let Some(this) = weak.upgrade() {
                    this.on_copy_file_from_local_completed_signal(signal);
                }
            }),
            Box::new(on_signal_connected),
        );
    }

    fn enumerate_storages(
        self: &Rc<Self>,
        callback: EnumerateStoragesCallback,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = self.method_call(&self.names.enumerate_storages);
        let weak: Weak<Self> = Rc::downgrade(self);
        self.proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_enumerate_storages(callback, error_callback, response);
                }
            }),
        );
    }

    fn get_storage_info(
        self: &Rc<Self>,
        member: &str,
        storage_name: &str,
        callback: GetStorageInfoCallback,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = self.method_call(member);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_string(storage_name);
        }
        let weak = Rc::downgrade(self);
        self.proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_get_storage_info(callback, error_callback, response);
                }
            }),
        );
    }

    fn open_storage(
        self: &Rc<Self>,
        storage_name: &str,
        mode: &str,
        callback: OpenStorageCallback,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = self.method_call(&self.names.open_storage);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_string(storage_name);
            debug_assert!(mode == self.names.read_only_mode || mode == self.names.read_write_mode);
            writer.append_string(mode);
        }
        let weak = Rc::downgrade(self);
        self.proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_open_storage(callback, error_callback, response);
                }
            }),
        );
    }

    fn close_storage(
        self: &Rc<Self>,
        handle: &str,
        callback: CloseStorageCallback,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = self.method_call(&self.names.close_storage);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_string(handle);
        }
        let weak = Rc::downgrade(self);
        self.proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_empty_reply(callback, error_callback, response);
                }
            }),
        );
    }

    fn create_directory(
        self: &Rc<Self>,
        handle: &str,
        parent_id: u32,
        directory_name: &str,
        callback: CreateDirectoryCallback,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = self.method_call(&self.names.create_directory);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_string(handle);
            writer.append_uint32(parent_id);
            writer.append_string(directory_name);
        }
        let weak = Rc::downgrade(self);
        self.proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_empty_reply(callback, error_callback, response);
                }
            }),
        );
    }

    fn read_directory_entry_ids(
        self: &Rc<Self>,
        handle: &str,
        file_id: u32,
        callback: ReadDirectoryEntryIdsCallback,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = self.method_call(&self.names.read_directory_entry_ids);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_string(handle);
            writer.append_uint32(file_id);
        }
        let weak = Rc::downgrade(self);
        self.proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_read_directory_ids(callback, error_callback, response);
                }
            }),
        );
    }

    fn get_file_info(
        self: &Rc<Self>,
        handle: &str,
        file_ids: &[u32],
        callback: GetFileInfoCallback,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = self.method_call(&self.names.get_file_info);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_string(handle);
            writer.append_array_of_uint32s(file_ids);
        }
        let weak = Rc::downgrade(self);
        self.proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_get_file_info(callback, error_callback, response);
                }
            }),
        );
    }

    fn read_file_chunk(
        self: &Rc<Self>,
        handle: &str,
        file_id: u32,
        offset: u32,
        bytes_to_read: u32,
        callback: ReadFileCallback,
        error_callback: ErrorCallback,
    ) {
        debug_assert!(bytes_to_read <= MAX_CHUNK_SIZE);
        let mut method_call = self.method_call(&self.names.read_file_chunk);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_string(handle);
            writer.append_uint32(file_id);
            writer.append_uint32(offset);
            writer.append_uint32(bytes_to_read);
        }
        let weak = Rc::downgrade(self);
        self.proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_read_file(callback, error_callback, response);
                }
            }),
        );
    }

    fn rename_object(
        self: &Rc<Self>,
        handle: &str,
        object_id: u32,
        new_name: &str,
        callback: RenameObjectCallback,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = self.method_call(&self.names.rename_object);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_string(handle);
            writer.append_uint32(object_id);
            writer.append_string(new_name);
        }
        let weak = Rc::downgrade(self);
        self.proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_empty_reply(callback, error_callback, response);
                }
            }),
        );
    }

    fn request_copy_file_from_local(
        self: &Rc<Self>,
        handle: &str,
        source_file_descriptor: i32,
        parent_id: u32,
        file_name: &str,
        callback: CopyFileFromLocalCallback,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = self.method_call(&self.names.request_copy_file_from_local);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_string(handle);
            writer.append_file_descriptor(source_file_descriptor);
            writer.append_uint32(parent_id);
            writer.append_string(file_name);
        }
        let weak = Rc::downgrade(self);
        self.proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_request_copy_file_from_local(callback, error_callback, response);
                }
            }),
        );
    }

    fn delete_object(
        self: &Rc<Self>,
        handle: &str,
        object_id: u32,
        callback: DeleteObjectCallback,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = self.method_call(&self.names.delete_object);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_string(handle);
            writer.append_uint32(object_id);
        }
        let weak = Rc::downgrade(self);
        self.proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_empty_reply(callback, error_callback, response);
                }
            }),
        );
    }

    fn listen_for_changes(self: &Rc<Self>, handler: MtpStorageEventHandler) {
        debug_assert!(!self.listen_for_changes_called.get());
        self.listen_for_changes_called.set(true);
        let events = [
            (&self.names.mtp_storage_attached, true),
            (&self.names.mtp_storage_detached, false),
        ];
        for (signal_name, is_attach) in events {
            let weak = Rc::downgrade(self);
            let handler = handler.clone();
            self.proxy.connect_to_signal(
                &self.names.interface,
                signal_name,
                Rc::new(move |signal: &Signal<T>| {
                    if weak.upgrade().is_some() {
                        on_mtp_storage_signal(handler.as_ref(), is_attach, signal);
                    }
                }),
                Box::new(on_signal_connected),
            );
        }
    }

    fn on_enumerate_storages(
        &self,
        callback: EnumerateStoragesCallback,
        error_callback: ErrorCallback,
        response: Option<&Response<T>>,
    ) {
        let Some(response) = response else {
            error_callback();
            return;
        };
        let mut reader = MessageReader::new(Some(&**response));
        let mut storage_names = Vec::new();
        if !reader.pop_array_of_strings(&mut storage_names) {
            // The C++ code logs the invalid response.
            error_callback();
            return;
        }
        callback(&storage_names);
    }

    fn on_get_storage_info(
        &self,
        callback: GetStorageInfoCallback,
        error_callback: ErrorCallback,
        response: Option<&Response<T>>,
    ) {
        let Some(response) = response else {
            error_callback();
            return;
        };
        let mut reader = MessageReader::new(Some(&**response));
        let mut bytes = Vec::new();
        let message = if reader.pop_array_of_bytes(&mut bytes) {
            self.decoder.parse_storage_info(&bytes)
        } else {
            None
        };
        let Some(message) = message else {
            // The C++ code logs the invalid response.
            error_callback();
            return;
        };
        callback(&mojo_storage_info_from_message(&message));
    }

    fn on_open_storage(
        &self,
        callback: OpenStorageCallback,
        error_callback: ErrorCallback,
        response: Option<&Response<T>>,
    ) {
        let Some(response) = response else {
            error_callback();
            return;
        };
        let mut reader = MessageReader::new(Some(&**response));
        let mut handle = String::new();
        if !reader.pop_string(&mut handle) {
            error_callback();
            return;
        }
        callback(&handle);
    }

    /// Handles the replies that carry no value and that call `callback` when
    /// the call succeeds. CloseStorage, CreateDirectory, RenameObject and
    /// DeleteObject use it.
    fn on_empty_reply(
        &self,
        callback: Box<dyn FnOnce()>,
        error_callback: ErrorCallback,
        response: Option<&Response<T>>,
    ) {
        if response.is_none() {
            error_callback();
            return;
        }
        callback();
    }

    fn on_read_directory_ids(
        &self,
        callback: ReadDirectoryEntryIdsCallback,
        error_callback: ErrorCallback,
        response: Option<&Response<T>>,
    ) {
        let Some(response) = response else {
            error_callback();
            return;
        };
        let mut reader = MessageReader::new(Some(&**response));
        let mut array_reader: MessageReader<T> = MessageReader::new(None);
        if !reader.pop_array(&mut array_reader) || reader.has_more_data() {
            error_callback();
            return;
        }
        let mut file_ids = Vec::new();
        while array_reader.has_more_data() {
            let mut file_id = 0u32;
            if !array_reader.pop_uint32(&mut file_id) {
                error_callback();
                return;
            }
            file_ids.push(file_id);
        }
        callback(&file_ids);
    }

    fn on_get_file_info(
        &self,
        callback: GetFileInfoCallback,
        error_callback: ErrorCallback,
        response: Option<&Response<T>>,
    ) {
        let Some(response) = response else {
            error_callback();
            return;
        };
        let mut reader = MessageReader::new(Some(&**response));
        let mut bytes = Vec::new();
        let entries = if reader.pop_array_of_bytes(&mut bytes) {
            self.decoder.parse_file_entries(&bytes)
        } else {
            None
        };
        // An entry whose file type the mojom enum cannot hold fails the reply.
        let file_entries: Option<Vec<MtpFileEntry>> =
            entries.and_then(|entries| entries.iter().map(mojo_file_entry_from_message).collect());
        let Some(file_entries) = file_entries else {
            // The C++ code logs the invalid response.
            error_callback();
            return;
        };
        callback(&file_entries);
    }

    fn on_read_file(
        &self,
        callback: ReadFileCallback,
        error_callback: ErrorCallback,
        response: Option<&Response<T>>,
    ) {
        let Some(response) = response else {
            error_callback();
            return;
        };
        let mut reader = MessageReader::new(Some(&**response));
        let mut data = Vec::new();
        if !reader.pop_array_of_bytes(&mut data) {
            error_callback();
            return;
        }
        callback(&data);
    }

    fn on_request_copy_file_from_local(
        &self,
        callback: CopyFileFromLocalCallback,
        error_callback: ErrorCallback,
        response: Option<&Response<T>>,
    ) {
        let Some(response) = response else {
            error_callback();
            return;
        };
        let mut request_id = 0i32;
        let mut reader = MessageReader::new(Some(&**response));
        if !reader.pop_int32(&mut request_id) {
            // The C++ code logs the failure to read the request id.
            error_callback();
            return;
        }
        self.copy_file_helper
            .borrow_mut()
            .on_request_started(request_id, callback, error_callback);
    }

    fn on_copy_file_from_local_completed_signal(&self, signal: &Signal<T>) {
        let mut reader = MessageReader::new(Some(&**signal));
        let mut request_id = 0i32;
        let mut success = false;
        let (request_id, success) =
            if !reader.pop_int32(&mut request_id) || !reader.pop_bool(&mut success) {
                // The C++ code logs the invalid signal, and reports no request id.
                (None, false)
            } else {
                (Some(request_id), success)
            };
        let (to_run, to_drop) = self
            .copy_file_helper
            .borrow_mut()
            .on_request_copy_file_from_local_completed_signal(request_id, success);
        drop(to_drop);
        if let Some(callback) = to_run {
            callback();
        }
        // The request ends after its callback, as in the C++ code. The helper is
        // borrowed again only after the callback has returned.
        self.copy_file_helper.borrow_mut().finish_request();
    }
}

/// D-Bus has message size limits. The largest chunk that ReadFileChunk asks for.
const MAX_CHUNK_SIZE: u32 = 1024 * 1024;

/// The client that the trait returns. It holds the state through an `Rc`, so
/// that the D-Bus callbacks can hold a `Weak` to it.
pub struct MediaTransferProtocolDaemonClientImpl<T: Transport> {
    inner: Rc<Inner<T>>,
}

impl<T: Transport> MediaTransferProtocolDaemonClientImpl<T> {
    fn new(bus: &Rc<Bus<T>>, names: MtpdNames, decoder: Rc<dyn MtpProtoDecoder>) -> Self {
        let proxy =
            bus.get_object_proxy(&names.service_name, &ObjectPath::new(&names.service_path));
        let inner = Rc::new(Inner {
            proxy,
            names,
            decoder,
            listen_for_changes_called: Cell::new(false),
            copy_file_helper: RefCell::new(CopyFileFromLocalHelper::default()),
        });
        inner.connect_copy_file_completed_signal();
        Self { inner }
    }
}

impl<T: Transport> MediaTransferProtocolDaemonClient for MediaTransferProtocolDaemonClientImpl<T> {
    fn enumerate_storages(
        &self,
        callback: EnumerateStoragesCallback,
        error_callback: ErrorCallback,
    ) {
        self.inner.enumerate_storages(callback, error_callback);
    }

    fn get_storage_info(
        &self,
        storage_name: &str,
        callback: GetStorageInfoCallback,
        error_callback: ErrorCallback,
    ) {
        let member = self.inner.names.get_storage_info.clone();
        self.inner
            .get_storage_info(&member, storage_name, callback, error_callback);
    }

    fn get_storage_info_from_device(
        &self,
        storage_name: &str,
        callback: GetStorageInfoCallback,
        error_callback: ErrorCallback,
    ) {
        let member = self.inner.names.get_storage_info_from_device.clone();
        self.inner
            .get_storage_info(&member, storage_name, callback, error_callback);
    }

    fn open_storage(
        &self,
        storage_name: &str,
        mode: &str,
        callback: OpenStorageCallback,
        error_callback: ErrorCallback,
    ) {
        self.inner
            .open_storage(storage_name, mode, callback, error_callback);
    }

    fn close_storage(
        &self,
        handle: &str,
        callback: CloseStorageCallback,
        error_callback: ErrorCallback,
    ) {
        self.inner.close_storage(handle, callback, error_callback);
    }

    fn create_directory(
        &self,
        handle: &str,
        parent_id: u32,
        directory_name: &str,
        callback: CreateDirectoryCallback,
        error_callback: ErrorCallback,
    ) {
        self.inner
            .create_directory(handle, parent_id, directory_name, callback, error_callback);
    }

    fn read_directory_entry_ids(
        &self,
        handle: &str,
        file_id: u32,
        callback: ReadDirectoryEntryIdsCallback,
        error_callback: ErrorCallback,
    ) {
        self.inner
            .read_directory_entry_ids(handle, file_id, callback, error_callback);
    }

    fn get_file_info(
        &self,
        handle: &str,
        file_ids: &[u32],
        callback: GetFileInfoCallback,
        error_callback: ErrorCallback,
    ) {
        self.inner
            .get_file_info(handle, file_ids, callback, error_callback);
    }

    fn read_file_chunk(
        &self,
        handle: &str,
        file_id: u32,
        offset: u32,
        bytes_to_read: u32,
        callback: ReadFileCallback,
        error_callback: ErrorCallback,
    ) {
        self.inner.read_file_chunk(
            handle,
            file_id,
            offset,
            bytes_to_read,
            callback,
            error_callback,
        );
    }

    fn rename_object(
        &self,
        handle: &str,
        object_id: u32,
        new_name: &str,
        callback: RenameObjectCallback,
        error_callback: ErrorCallback,
    ) {
        self.inner
            .rename_object(handle, object_id, new_name, callback, error_callback);
    }

    fn request_copy_file_from_local(
        &self,
        handle: &str,
        source_file_descriptor: i32,
        parent_id: u32,
        file_name: &str,
        callback: CopyFileFromLocalCallback,
        error_callback: ErrorCallback,
    ) {
        self.inner.request_copy_file_from_local(
            handle,
            source_file_descriptor,
            parent_id,
            file_name,
            callback,
            error_callback,
        );
    }

    fn delete_object(
        &self,
        handle: &str,
        object_id: u32,
        callback: DeleteObjectCallback,
        error_callback: ErrorCallback,
    ) {
        self.inner
            .delete_object(handle, object_id, callback, error_callback);
    }

    fn listen_for_changes(&self, handler: MtpStorageEventHandler) {
        self.inner.listen_for_changes(handler);
    }
}

/// Creates a client on `bus` for the daemon named by `names`. `decoder` reads
/// the protocol buffer replies.
pub fn create<T: Transport>(
    bus: &Rc<Bus<T>>,
    names: MtpdNames,
    decoder: Rc<dyn MtpProtoDecoder>,
) -> Box<dyn MediaTransferProtocolDaemonClient> {
    Box::new(MediaTransferProtocolDaemonClientImpl::new(
        bus, names, decoder,
    ))
}

#[cfg(test)]
mod copy_helper_tests {
    use super::*;

    fn noop() -> Box<dyn FnOnce()> {
        Box::new(|| {})
    }

    #[test]
    fn success_runs_the_success_callback_while_the_request_is_in_progress() {
        let mut helper = CopyFileFromLocalHelper::default();
        let ran = Rc::new(Cell::new(false));
        let ran_in_callback = ran.clone();
        helper.on_request_started(7, Box::new(move || ran_in_callback.set(true)), noop());
        let (to_run, to_drop) =
            helper.on_request_copy_file_from_local_completed_signal(Some(7), true);
        drop(to_drop);
        assert_eq!(helper.current_request_id, Some(7));
        let Some(callback) = to_run else {
            panic!("the success callback was not returned");
        };
        callback();
        assert!(ran.get());
        helper.finish_request();
        assert_eq!(helper.current_request_id, None);
        assert!(helper.callback.is_none());
        assert!(helper.error_callback.is_none());
    }

    #[test]
    fn a_different_request_id_runs_the_error_callback() {
        let mut helper = CopyFileFromLocalHelper::default();
        let failed = Rc::new(Cell::new(false));
        let failed_in_callback = failed.clone();
        helper.on_request_started(7, noop(), Box::new(move || failed_in_callback.set(true)));
        let (to_run, to_drop) =
            helper.on_request_copy_file_from_local_completed_signal(Some(8), true);
        drop(to_drop);
        if let Some(callback) = to_run {
            callback();
        }
        assert!(failed.get());
        helper.finish_request();
        assert_eq!(helper.current_request_id, None);
    }

    #[test]
    fn an_unexpected_signal_changes_nothing() {
        let mut helper = CopyFileFromLocalHelper::default();
        let (to_run, to_drop) =
            helper.on_request_copy_file_from_local_completed_signal(Some(1), true);
        assert!(to_run.is_none());
        assert!(to_drop.is_none());
        assert_eq!(helper.current_request_id, None);
    }

    #[test]
    #[should_panic(expected = "already in progress")]
    fn a_new_request_from_inside_the_callback_is_refused() {
        let mut helper = CopyFileFromLocalHelper::default();
        helper.on_request_started(7, noop(), noop());
        let (to_run, _) = helper.on_request_copy_file_from_local_completed_signal(Some(7), true);
        // The callback runs while the request is still in progress, so a new
        // request is refused, as the C++ CHECK refuses it.
        assert!(to_run.is_some());
        helper.on_request_started(8, noop(), noop());
    }
}
