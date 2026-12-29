// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/media_transfer_protocol/mtp_device_manager.h` and
//! `mtp_device_manager.cc`.
//!
//! The manager is the `device.mojom.MtpManager` implementation. It keeps the
//! storages that the MTP daemon has attached, the open storage handles, and one
//! queue of reply callbacks per daemon call. The daemon answers in the order
//! of the requests, so each reply runs the callback at the front of its queue.
//!
//! The D-Bus bus of the C++ code (`ash::DBusThreadManager::GetSystemBus()`) is
//! passed in as a [`MtpDaemonBus`]. The daemon client itself comes from
//! `services_device_s5`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingRemote, ReceiverSet, Remote};
use chromium_mojom::services::device::public::mojom::mtp_file_entry::MtpFileEntry;
use chromium_mojom::services::device::public::mojom::mtp_manager::{MtpManager, MtpManagerClient};
use chromium_mojom::services::device::public::mojom::mtp_storage_info::MtpStorageInfo;
use dbus_s2::bus::{Bus, GetServiceOwnerCallback, ServiceOwnerChangeCallback};
use dbus_s2::transport::Transport;
use services_device_s5::media_transfer_protocol_daemon_client::{
    create as create_daemon_client, MediaTransferProtocolDaemonClient, MtpProtoDecoder,
    MtpStorageEventHandler, MtpdNames,
};

/// The D-Bus calls that the manager makes on the system bus.
pub trait MtpDaemonBus {
    /// `dbus::Bus::ListenForServiceOwnerChange()`.
    fn listen_for_service_owner_change(
        &self,
        service_name: &str,
        callback: ServiceOwnerChangeCallback,
    );
    /// `dbus::Bus::UnlistenForServiceOwnerChange()`.
    fn unlisten_for_service_owner_change(
        &self,
        service_name: &str,
        callback: ServiceOwnerChangeCallback,
    );
    /// `dbus::Bus::GetServiceOwner()`.
    fn get_service_owner(&self, service_name: &str, callback: GetServiceOwnerCallback);
    /// `MediaTransferProtocolDaemonClient::Create()`.
    fn create_daemon_client(
        &self,
        names: MtpdNames,
        decoder: Rc<dyn MtpProtoDecoder>,
    ) -> Box<dyn MediaTransferProtocolDaemonClient>;
}

/// A bus of the `dbus_s2` crate, as [`MtpDaemonBus`].
pub struct BusHandle<T: Transport>(pub Rc<Bus<T>>);

impl<T: Transport> MtpDaemonBus for BusHandle<T> {
    fn listen_for_service_owner_change(
        &self,
        service_name: &str,
        callback: ServiceOwnerChangeCallback,
    ) {
        self.0
            .listen_for_service_owner_change(service_name, callback);
    }

    fn unlisten_for_service_owner_change(
        &self,
        service_name: &str,
        callback: ServiceOwnerChangeCallback,
    ) {
        self.0
            .unlisten_for_service_owner_change(service_name, callback);
    }

    fn get_service_owner(&self, service_name: &str, callback: GetServiceOwnerCallback) {
        self.0.get_service_owner(service_name, callback);
    }

    fn create_daemon_client(
        &self,
        names: MtpdNames,
        decoder: Rc<dyn MtpProtoDecoder>,
    ) -> Box<dyn MediaTransferProtocolDaemonClient> {
        create_daemon_client(&self.0, names, decoder)
    }
}

/// Pops the front callback of a queue, with its borrow ended, so that the
/// callback can run and queue more requests.
fn pop_front<F>(queue: &RefCell<VecDeque<F>>) -> Option<F> {
    queue.borrow_mut().pop_front()
}

/// The `MtpManager` that a receiver of the manager is bound to.
///
/// The receiver holds this forwarding target, not the manager itself, so that
/// the manager does not own a cycle through its own receivers.
struct ManagerTarget(Weak<MtpDeviceManager>);

/// Forwards each call to the manager, if it still exists.
macro_rules! forward {
    ($self:ident . $method:ident ( $($arg:ident),* )) => {
        if let Some(manager) = $self.0.upgrade() {
            manager.$method($($arg),*);
        }
    };
}

impl MtpManager for ManagerTarget {
    fn enumerate_storages_and_set_client(
        &self,
        client: PendingRemote<dyn MtpManagerClient>,
        callback: Box<dyn FnOnce(Vec<MtpStorageInfo>)>,
    ) {
        forward!(self.enumerate_storages_and_set_client(client, callback));
    }

    fn get_storage_info(&self, storage_name: String, callback: Box<dyn FnOnce(MtpStorageInfo)>) {
        forward!(self.get_storage_info(storage_name, callback));
    }

    fn get_storage_info_from_device(
        &self,
        storage_name: String,
        callback: Box<dyn FnOnce(MtpStorageInfo, bool)>,
    ) {
        forward!(self.get_storage_info_from_device(storage_name, callback));
    }

    fn open_storage(
        &self,
        storage_name: String,
        mode: String,
        callback: Box<dyn FnOnce(String, bool)>,
    ) {
        forward!(self.open_storage(storage_name, mode, callback));
    }

    fn close_storage(&self, storage_handle: String, callback: Box<dyn FnOnce(bool)>) {
        forward!(self.close_storage(storage_handle, callback));
    }

    fn create_directory(
        &self,
        storage_handle: String,
        parent_id: u32,
        directory_name: String,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        forward!(self.create_directory(storage_handle, parent_id, directory_name, callback));
    }

    fn read_directory_entry_ids(
        &self,
        storage_handle: String,
        file_id: u32,
        callback: Box<dyn FnOnce(Vec<u32>, bool)>,
    ) {
        forward!(self.read_directory_entry_ids(storage_handle, file_id, callback));
    }

    fn read_file_chunk(
        &self,
        storage_handle: String,
        file_id: u32,
        offset: u32,
        count: u32,
        callback: Box<dyn FnOnce(String, bool)>,
    ) {
        forward!(self.read_file_chunk(storage_handle, file_id, offset, count, callback));
    }

    fn get_file_info(
        &self,
        storage_handle: String,
        file_ids: Vec<u32>,
        callback: Box<dyn FnOnce(Vec<MtpFileEntry>, bool)>,
    ) {
        forward!(self.get_file_info(storage_handle, file_ids, callback));
    }

    fn rename_object(
        &self,
        storage_handle: String,
        object_id: u32,
        new_name: String,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        forward!(self.rename_object(storage_handle, object_id, new_name, callback));
    }

    fn copy_file_from_local(
        &self,
        storage_handle: String,
        source_file_descriptor: i64,
        parent_id: u32,
        file_name: String,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        forward!(self.copy_file_from_local(
            storage_handle,
            source_file_descriptor,
            parent_id,
            file_name,
            callback
        ));
    }

    fn delete_object(
        &self,
        storage_handle: String,
        object_id: u32,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        forward!(self.delete_object(storage_handle, object_id, callback));
    }
}

/// A reply that carries one flag: `error`.
type FlagCallback = Box<dyn FnOnce(bool)>;
/// A reply that carries a string and `error`.
type StringCallback = Box<dyn FnOnce(String, bool)>;
/// A reply that carries storage info and `error`.
type StorageInfoCallback = Box<dyn FnOnce(MtpStorageInfo, bool)>;
/// A reply that carries file ids and `error`.
type FileIdsCallback = Box<dyn FnOnce(Vec<u32>, bool)>;
/// A reply that carries file entries and `error`.
type FileEntriesCallback = Box<dyn FnOnce(Vec<MtpFileEntry>, bool)>;

/// The callback queues of the manager, one per daemon call that has a reply.
#[derive(Default)]
struct CallbackQueues {
    get_storage_info_from_device: RefCell<VecDeque<StorageInfoCallback>>,
    open_storage: RefCell<VecDeque<StringCallback>>,
    /// (callback, handle), as in the C++ `std::pair`.
    close_storage: RefCell<VecDeque<(FlagCallback, String)>>,
    create_directory: RefCell<VecDeque<FlagCallback>>,
    read_directory: RefCell<VecDeque<FileIdsCallback>>,
    read_file: RefCell<VecDeque<StringCallback>>,
    get_file_info: RefCell<VecDeque<FileEntriesCallback>>,
    rename_object: RefCell<VecDeque<FlagCallback>>,
    copy_file_from_local: RefCell<VecDeque<FlagCallback>>,
    delete_object: RefCell<VecDeque<FlagCallback>>,
}

/// This is the implementation of `device::mojom::MtpManager`, which provides
/// various methods to get information of MTP (Media Transfer Protocol)
/// devices.
pub struct MtpDeviceManager {
    weak_self: Weak<MtpDeviceManager>,
    names: MtpdNames,
    decoder: Rc<dyn MtpProtoDecoder>,
    /// `nullptr` in the C++ unit tests.
    bus: Option<Rc<dyn MtpDaemonBus>>,
    /// The callback that the bus calls on an owner change. Kept, so that the
    /// same callback can be removed again.
    owner_changed_callback: ServiceOwnerChangeCallback,
    /// The mtpd client. Kept in an `Rc` so that a call can run without the
    /// borrow of this field.
    mtp_client: RefCell<Option<Rc<dyn MediaTransferProtocolDaemonClient>>>,
    receivers: ReceiverSet<dyn MtpManager>,
    /// The client that is told about attached and detached storages.
    client: RefCell<Option<Remote<dyn MtpManagerClient>>>,
    /// Attached storages, by name.
    storage_info_map: RefCell<BTreeMap<String, MtpStorageInfo>>,
    /// Open storage handles.
    handles: RefCell<BTreeSet<String>>,
    current_mtpd_owner: RefCell<String>,
    callbacks: CallbackQueues,
}

impl MtpDeviceManager {
    /// `MtpDeviceManager()`. Listens for owner changes of the mtpd service,
    /// since the service may not run yet, and asks for its current owner.
    ///
    /// `names` are the D-Bus names of the daemon: the service name is the one
    /// that the C++ code takes from `mtpd::kMtpdServiceName`.
    pub fn new(
        bus: Option<Rc<dyn MtpDaemonBus>>,
        names: MtpdNames,
        decoder: Rc<dyn MtpProtoDecoder>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<MtpDeviceManager>| {
            let weak_for_owner = weak.clone();
            let owner_changed_callback: ServiceOwnerChangeCallback = Rc::new(move |owner: &str| {
                if let Some(manager) = weak_for_owner.upgrade() {
                    manager.finish_setup_on_origin_thread(owner);
                }
            });
            if let Some(bus) = &bus {
                let service_name = names.service_name.clone();
                bus.listen_for_service_owner_change(&service_name, owner_changed_callback.clone());
                let weak_for_query = weak.clone();
                bus.get_service_owner(
                    &service_name,
                    Box::new(move |owner: &str| {
                        if let Some(manager) = weak_for_query.upgrade() {
                            manager.finish_setup_on_origin_thread(owner);
                        }
                    }),
                );
            }
            Self {
                weak_self: weak.clone(),
                names,
                decoder,
                bus,
                owner_changed_callback,
                mtp_client: RefCell::new(None),
                receivers: ReceiverSet::default(),
                client: RefCell::new(None),
                storage_info_map: RefCell::new(BTreeMap::new()),
                handles: RefCell::new(BTreeSet::new()),
                current_mtpd_owner: RefCell::new(String::new()),
                callbacks: CallbackQueues::default(),
            }
        })
    }

    /// `AddReceiver()`: binds a new receiver to this manager.
    pub fn add_receiver(
        &self,
        receiver: chromium_mojom::bindings::PendingReceiver<dyn MtpManager>,
    ) {
        let target: Rc<dyn MtpManager> = Rc::new(ManagerTarget(self.weak_self.clone()));
        self.receivers.add(target, receiver);
    }

    /// `Initialize()`: creates the manager on `bus`. `None` for a system
    /// without a bus, as with a null `GetSystemBus()`.
    pub fn initialize(
        bus: Option<Rc<dyn MtpDaemonBus>>,
        names: MtpdNames,
        decoder: Rc<dyn MtpProtoDecoder>,
    ) -> Rc<Self> {
        Self::new(bus, names, decoder)
    }

    /// The mtpd client, if the service has an owner.
    fn client(&self) -> Option<Rc<dyn MediaTransferProtocolDaemonClient>> {
        self.mtp_client.borrow().clone()
    }

    /// `EnumerateStoragesAndSetClient()`.
    fn enumerate_storages_and_set_client(
        &self,
        client: PendingRemote<dyn MtpManagerClient>,
        callback: Box<dyn FnOnce(Vec<MtpStorageInfo>)>,
    ) {
        // Return all available storage info.
        let list: Vec<MtpStorageInfo> = self.storage_info_map.borrow().values().cloned().collect();
        callback(list);
        // Set the client. A pending remote is always bound in this port.
        *self.client.borrow_mut() = Some(client.bind());
    }

    /// `GetStorageInfo()`. The C++ replies with a null pointer for an unknown
    /// storage. The mojom reply here is a value, so an unknown storage gives
    /// the default value, whose `storage_name` is empty.
    fn get_storage_info(&self, storage_name: String, callback: Box<dyn FnOnce(MtpStorageInfo)>) {
        let info = self
            .storage_info_map
            .borrow()
            .get(&storage_name)
            .cloned()
            .unwrap_or_default();
        callback(info);
    }

    /// `GetStorageInfoFromDevice()`.
    fn get_storage_info_from_device(
        &self,
        storage_name: String,
        callback: Box<dyn FnOnce(MtpStorageInfo, bool)>,
    ) {
        let Some(client) = self
            .client()
            .filter(|_| self.storage_info_map.borrow().contains_key(&storage_name))
        else {
            callback(MtpStorageInfo::default(), true);
            return;
        };
        self.callbacks
            .get_storage_info_from_device
            .borrow_mut()
            .push_back(callback);
        let weak_ok = self.weak_self.clone();
        let weak_err = self.weak_self.clone();
        client.get_storage_info_from_device(
            &storage_name,
            Box::new(move |info: &MtpStorageInfo| {
                if let Some(manager) = weak_ok.upgrade() {
                    manager.on_get_storage_info_from_device(info);
                }
            }),
            Box::new(move || {
                if let Some(manager) = weak_err.upgrade() {
                    manager.on_get_storage_info_from_device_error();
                }
            }),
        );
    }

    /// `OpenStorage()`.
    fn open_storage(
        &self,
        storage_name: String,
        mode: String,
        callback: Box<dyn FnOnce(String, bool)>,
    ) {
        let Some(client) = self
            .client()
            .filter(|_| self.storage_info_map.borrow().contains_key(&storage_name))
        else {
            callback(String::new(), true);
            return;
        };
        self.callbacks.open_storage.borrow_mut().push_back(callback);
        let weak_ok = self.weak_self.clone();
        let weak_err = self.weak_self.clone();
        client.open_storage(
            &storage_name,
            &mode,
            Box::new(move |handle: &str| {
                if let Some(manager) = weak_ok.upgrade() {
                    manager.on_open_storage(handle);
                }
            }),
            Box::new(move || {
                if let Some(manager) = weak_err.upgrade() {
                    manager.on_open_storage_error();
                }
            }),
        );
    }

    /// `CloseStorage()`.
    fn close_storage(&self, storage_handle: String, callback: Box<dyn FnOnce(bool)>) {
        let Some(client) = self
            .client()
            .filter(|_| self.handles.borrow().contains(&storage_handle))
        else {
            callback(true);
            return;
        };
        self.callbacks
            .close_storage
            .borrow_mut()
            .push_back((callback, storage_handle.clone()));
        let weak_ok = self.weak_self.clone();
        let weak_err = self.weak_self.clone();
        client.close_storage(
            &storage_handle,
            Box::new(move || {
                if let Some(manager) = weak_ok.upgrade() {
                    manager.on_close_storage();
                }
            }),
            Box::new(move || {
                if let Some(manager) = weak_err.upgrade() {
                    manager.on_close_storage_error();
                }
            }),
        );
    }

    /// `CreateDirectory()`.
    fn create_directory(
        &self,
        storage_handle: String,
        parent_id: u32,
        directory_name: String,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let Some(client) = self
            .client()
            .filter(|_| self.handles.borrow().contains(&storage_handle))
        else {
            callback(true);
            return;
        };
        self.callbacks
            .create_directory
            .borrow_mut()
            .push_back(callback);
        let weak_ok = self.weak_self.clone();
        let weak_err = self.weak_self.clone();
        client.create_directory(
            &storage_handle,
            parent_id,
            &directory_name,
            Box::new(move || {
                if let Some(manager) = weak_ok.upgrade() {
                    manager.on_create_directory(false);
                }
            }),
            Box::new(move || {
                if let Some(manager) = weak_err.upgrade() {
                    manager.on_create_directory(true);
                }
            }),
        );
    }

    /// `ReadDirectoryEntryIds()`.
    fn read_directory_entry_ids(
        &self,
        storage_handle: String,
        file_id: u32,
        callback: Box<dyn FnOnce(Vec<u32>, bool)>,
    ) {
        let Some(client) = self
            .client()
            .filter(|_| self.handles.borrow().contains(&storage_handle))
        else {
            callback(Vec::new(), true);
            return;
        };
        self.callbacks
            .read_directory
            .borrow_mut()
            .push_back(callback);
        let weak_ok = self.weak_self.clone();
        let weak_err = self.weak_self.clone();
        client.read_directory_entry_ids(
            &storage_handle,
            file_id,
            Box::new(move |file_ids: &[u32]| {
                if let Some(manager) = weak_ok.upgrade() {
                    manager.on_read_directory_entry_ids(file_ids);
                }
            }),
            Box::new(move || {
                if let Some(manager) = weak_err.upgrade() {
                    manager.on_read_directory_error();
                }
            }),
        );
    }

    /// `ReadFileChunk()`.
    fn read_file_chunk(
        &self,
        storage_handle: String,
        file_id: u32,
        offset: u32,
        count: u32,
        callback: Box<dyn FnOnce(String, bool)>,
    ) {
        let Some(client) = self
            .client()
            .filter(|_| self.handles.borrow().contains(&storage_handle))
        else {
            callback(String::new(), true);
            return;
        };
        self.callbacks.read_file.borrow_mut().push_back(callback);
        let weak_ok = self.weak_self.clone();
        let weak_err = self.weak_self.clone();
        client.read_file_chunk(
            &storage_handle,
            file_id,
            offset,
            count,
            Box::new(move |data: &[u8]| {
                if let Some(manager) = weak_ok.upgrade() {
                    manager.on_read_file(data);
                }
            }),
            Box::new(move || {
                if let Some(manager) = weak_err.upgrade() {
                    manager.on_read_file_error();
                }
            }),
        );
    }

    /// `GetFileInfo()`.
    fn get_file_info(
        &self,
        storage_handle: String,
        file_ids: Vec<u32>,
        callback: Box<dyn FnOnce(Vec<MtpFileEntry>, bool)>,
    ) {
        let Some(client) = self
            .client()
            .filter(|_| self.handles.borrow().contains(&storage_handle))
        else {
            callback(Vec::new(), true);
            return;
        };
        self.callbacks
            .get_file_info
            .borrow_mut()
            .push_back(callback);
        let weak_ok = self.weak_self.clone();
        let weak_err = self.weak_self.clone();
        client.get_file_info(
            &storage_handle,
            &file_ids,
            Box::new(move |entries: &[MtpFileEntry]| {
                if let Some(manager) = weak_ok.upgrade() {
                    manager.on_get_file_info(entries);
                }
            }),
            Box::new(move || {
                if let Some(manager) = weak_err.upgrade() {
                    manager.on_get_file_info_error();
                }
            }),
        );
    }

    /// `RenameObject()`.
    fn rename_object(
        &self,
        storage_handle: String,
        object_id: u32,
        new_name: String,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let Some(client) = self
            .client()
            .filter(|_| self.handles.borrow().contains(&storage_handle))
        else {
            callback(true);
            return;
        };
        self.callbacks
            .rename_object
            .borrow_mut()
            .push_back(callback);
        let weak_ok = self.weak_self.clone();
        let weak_err = self.weak_self.clone();
        client.rename_object(
            &storage_handle,
            object_id,
            &new_name,
            Box::new(move || {
                if let Some(manager) = weak_ok.upgrade() {
                    manager.on_rename_object(false);
                }
            }),
            Box::new(move || {
                if let Some(manager) = weak_err.upgrade() {
                    manager.on_rename_object(true);
                }
            }),
        );
    }

    /// `CopyFileFromLocal()`.
    fn copy_file_from_local(
        &self,
        storage_handle: String,
        source_file_descriptor: i64,
        parent_id: u32,
        file_name: String,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let Some(client) = self
            .client()
            .filter(|_| self.handles.borrow().contains(&storage_handle))
        else {
            callback(true);
            return;
        };
        self.callbacks
            .copy_file_from_local
            .borrow_mut()
            .push_back(callback);
        let weak_ok = self.weak_self.clone();
        let weak_err = self.weak_self.clone();
        // The C++ passes the int64 to an `int` parameter, which truncates it.
        client.request_copy_file_from_local(
            &storage_handle,
            source_file_descriptor as i32,
            parent_id,
            &file_name,
            Box::new(move || {
                if let Some(manager) = weak_ok.upgrade() {
                    manager.on_copy_file_from_local(false);
                }
            }),
            Box::new(move || {
                if let Some(manager) = weak_err.upgrade() {
                    manager.on_copy_file_from_local(true);
                }
            }),
        );
    }

    /// `DeleteObject()`.
    fn delete_object(
        &self,
        storage_handle: String,
        object_id: u32,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let Some(client) = self
            .client()
            .filter(|_| self.handles.borrow().contains(&storage_handle))
        else {
            callback(true);
            return;
        };
        self.callbacks
            .delete_object
            .borrow_mut()
            .push_back(callback);
        let weak_ok = self.weak_self.clone();
        let weak_err = self.weak_self.clone();
        client.delete_object(
            &storage_handle,
            object_id,
            Box::new(move || {
                if let Some(manager) = weak_ok.upgrade() {
                    manager.on_delete_object(false);
                }
            }),
            Box::new(move || {
                if let Some(manager) = weak_err.upgrade() {
                    manager.on_delete_object(true);
                }
            }),
        );
    }

    // Private methods.

    /// `OnStorageAttached()`. Asks the daemon for the storage's info. Does
    /// nothing without a daemon client.
    fn on_storage_attached(&self, storage_name: &str) {
        let Some(client) = self.client() else {
            return;
        };
        let weak = self.weak_self.clone();
        client.get_storage_info(
            storage_name,
            Box::new(move |info: &MtpStorageInfo| {
                if let Some(manager) = weak.upgrade() {
                    manager.on_get_storage_info(info);
                }
            }),
            Box::new(|| {}),
        );
    }

    /// `OnStorageDetached()`.
    fn on_storage_detached(&self, storage_name: &str) {
        if self
            .storage_info_map
            .borrow_mut()
            .remove(storage_name)
            .is_none()
        {
            // This can happen for a storage where
            // MediaTransferProtocolDaemonClient::GetStorageInfo() failed.
            // Return to avoid giving client phantom detach events.
            return;
        }
        // Notify the bound MtpManagerClient.
        if let Some(client) = self.client.borrow().as_ref() {
            let name = storage_name.to_owned();
            client.call(move |c| c.storage_detached(name));
        }
    }

    /// `OnStorageChanged()`.
    fn on_storage_changed(&self, is_attach: bool, storage_name: &str) {
        debug_assert!(self.client().is_some());
        if is_attach {
            self.on_storage_attached(storage_name);
        } else {
            self.on_storage_detached(storage_name);
        }
    }

    /// `OnEnumerateStorages()`.
    fn on_enumerate_storages(&self, storage_names: &[String]) {
        for name in storage_names {
            if self.storage_info_map.borrow().contains_key(name) {
                // OnStorageChanged() might have gotten called first.
                continue;
            }
            self.on_storage_attached(name);
        }
    }

    /// `OnGetStorageInfo()`.
    fn on_get_storage_info(&self, storage_info: &MtpStorageInfo) {
        let storage_name = storage_info.storage_name.clone();
        if self.storage_info_map.borrow().contains_key(&storage_name) {
            // This should not happen, since the manager only enumerates the
            // storages once. C++ dumps here (DUMP_WILL_BE_NOTREACHED) and
            // this port only returns, without the crash dump.
            return;
        }
        // New storage. Add it and let the bound client know.
        self.storage_info_map
            .borrow_mut()
            .insert(storage_name, storage_info.clone());
        if let Some(client) = self.client.borrow().as_ref() {
            let info = storage_info.clone();
            client.call(move |c| c.storage_attached(info));
        }
    }

    /// `OnGetStorageInfoFromDevice()`.
    fn on_get_storage_info_from_device(&self, storage_info: &MtpStorageInfo) {
        if let Some(callback) = pop_front(&self.callbacks.get_storage_info_from_device) {
            callback(storage_info.clone(), false);
        }
    }

    /// `OnGetStorageInfoFromDeviceError()`.
    fn on_get_storage_info_from_device_error(&self) {
        if let Some(callback) = pop_front(&self.callbacks.get_storage_info_from_device) {
            callback(MtpStorageInfo::default(), true);
        }
    }

    /// `OnOpenStorage()`.
    ///
    /// # Panics
    ///
    /// When the daemon opens a handle that is already open, as C++ `NOTREACHED()`.
    fn on_open_storage(&self, handle: &str) {
        let is_new = self.handles.borrow_mut().insert(handle.to_owned());
        assert!(is_new, "OpenStorage replied with a handle that is open");
        if let Some(callback) = pop_front(&self.callbacks.open_storage) {
            callback(handle.to_owned(), false);
        }
    }

    /// `OnOpenStorageError()`.
    fn on_open_storage_error(&self) {
        if let Some(callback) = pop_front(&self.callbacks.open_storage) {
            callback(String::new(), true);
        }
    }

    /// `OnCloseStorage()`.
    ///
    /// # Panics
    ///
    /// When the daemon closes a handle that is not open, as C++ `NOTREACHED()`.
    fn on_close_storage(&self) {
        let front_handle = self
            .callbacks
            .close_storage
            .borrow()
            .front()
            .map(|(_, handle)| handle.clone());
        let Some(handle) = front_handle else {
            return;
        };
        let was_open = self.handles.borrow_mut().remove(&handle);
        assert!(
            was_open,
            "CloseStorage replied for a handle that is not open"
        );
        if let Some((callback, _)) = pop_front(&self.callbacks.close_storage) {
            callback(false);
        }
    }

    /// `OnCloseStorageError()`.
    fn on_close_storage_error(&self) {
        if let Some((callback, _)) = pop_front(&self.callbacks.close_storage) {
            callback(true);
        }
    }

    /// `OnCreateDirectory()` and `OnCreateDirectoryError()`.
    fn on_create_directory(&self, error: bool) {
        if let Some(callback) = pop_front(&self.callbacks.create_directory) {
            callback(error);
        }
    }

    /// `OnReadDirectoryEntryIds()`.
    fn on_read_directory_entry_ids(&self, file_ids: &[u32]) {
        if let Some(callback) = pop_front(&self.callbacks.read_directory) {
            callback(file_ids.to_vec(), false);
        }
    }

    /// `OnReadDirectoryError()`.
    fn on_read_directory_error(&self) {
        if let Some(callback) = pop_front(&self.callbacks.read_directory) {
            callback(Vec::new(), true);
        }
    }

    /// `OnReadFile()`. The mojom reply is a string, so the bytes must be
    /// UTF-8. Other bytes are reported as an error, with an empty string.
    fn on_read_file(&self, data: &[u8]) {
        let Some(callback) = pop_front(&self.callbacks.read_file) else {
            return;
        };
        match String::from_utf8(data.to_vec()) {
            Ok(text) => callback(text, false),
            Err(_) => callback(String::new(), true),
        }
    }

    /// `OnReadFileError()`.
    fn on_read_file_error(&self) {
        if let Some(callback) = pop_front(&self.callbacks.read_file) {
            callback(String::new(), true);
        }
    }

    /// `OnGetFileInfo()`.
    fn on_get_file_info(&self, entries: &[MtpFileEntry]) {
        if let Some(callback) = pop_front(&self.callbacks.get_file_info) {
            callback(entries.to_vec(), false);
        }
    }

    /// `OnGetFileInfoError()`.
    fn on_get_file_info_error(&self) {
        if let Some(callback) = pop_front(&self.callbacks.get_file_info) {
            callback(Vec::new(), true);
        }
    }

    /// `OnRenameObject()` and `OnRenameObjectError()`.
    fn on_rename_object(&self, error: bool) {
        if let Some(callback) = pop_front(&self.callbacks.rename_object) {
            callback(error);
        }
    }

    /// `OnCopyFileFromLocal()` and `OnCopyFileFromLocalError()`.
    fn on_copy_file_from_local(&self, error: bool) {
        if let Some(callback) = pop_front(&self.callbacks.copy_file_from_local) {
            callback(error);
        }
    }

    /// `OnDeleteObject()` and `OnDeleteObjectError()`.
    fn on_delete_object(&self, error: bool) {
        if let Some(callback) = pop_front(&self.callbacks.delete_object) {
            callback(error);
        }
    }

    /// `FinishSetupOnOriginThread()`: called with the current owner of the
    /// mtpd service, which is empty when it has none.
    fn finish_setup_on_origin_thread(&self, mtpd_service_owner: &str) {
        if mtpd_service_owner == self.current_mtpd_owner.borrow().as_str() {
            return;
        }
        // In the case of a new service owner, clear `storage_info_map`.
        // Assume all storages have been disconnected. If there is a new
        // service owner, reconnecting to it will reconnect all the storages as
        // well.
        let storage_names: Vec<String> = self.storage_info_map.borrow().keys().cloned().collect();
        for name in &storage_names {
            self.on_storage_detached(name);
        }

        if mtpd_service_owner.is_empty() {
            self.current_mtpd_owner.borrow_mut().clear();
            *self.mtp_client.borrow_mut() = None;
            return;
        }
        *self.current_mtpd_owner.borrow_mut() = mtpd_service_owner.to_owned();

        // The bus must be valid here. Otherwise, how did this method get
        // called as a callback in the first place?
        let Some(bus) = self.bus.clone() else {
            return;
        };
        let client: Rc<dyn MediaTransferProtocolDaemonClient> =
            Rc::from(bus.create_daemon_client(self.names.clone(), self.decoder.clone()));
        *self.mtp_client.borrow_mut() = Some(client.clone());

        // Set up signals and start initializing `storage_info_map`.
        let weak = self.weak_self.clone();
        let handler: MtpStorageEventHandler = Rc::new(move |is_attach: bool, name: &str| {
            if let Some(manager) = weak.upgrade() {
                manager.on_storage_changed(is_attach, name);
            }
        });
        client.listen_for_changes(handler);
        let weak_enumerate = self.weak_self.clone();
        client.enumerate_storages(
            Box::new(move |names: &[String]| {
                if let Some(manager) = weak_enumerate.upgrade() {
                    manager.on_enumerate_storages(names);
                }
            }),
            Box::new(|| {}),
        );
    }
}

impl Drop for MtpDeviceManager {
    fn drop(&mut self) {
        if let Some(bus) = &self.bus {
            bus.unlisten_for_service_owner_change(
                &self.names.service_name,
                self.owner_changed_callback.clone(),
            );
        }
    }
}
