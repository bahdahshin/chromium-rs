// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_remote_gatt_characteristic.h` and `.cc`.
//!
//! The C++ class is abstract: the platform classes (BlueZ, Floss, and others)
//! implement the pure virtual methods, and the base class holds the
//! descriptors and the logic of the notification sessions. Here the platform
//! is [`BluetoothRemoteGattCharacteristicPlatform`], and the base class is the
//! handle [`BluetoothRemoteGattCharacteristic`].
//!
//! The notification sessions are started and stopped in turn: a queue of
//! commands runs one at a time, and the platform answers later, through the
//! callbacks it is given. Those callbacks must reach the characteristic after
//! the call that started the work has returned, so the state is shared. The
//! handle is an `Rc` and the callbacks hold a `Weak`, like the C++
//! `WeakPtr`. A callback that finds the characteristic gone does nothing.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use device_bluetooth_s1::bluetooth_gatt_characteristic::{
    BluetoothGattCharacteristic, NotificationType, Permissions, Properties, PROPERTY_INDICATE,
    PROPERTY_NOTIFY,
};
use device_bluetooth_s1::bluetooth_gatt_descriptor::client_characteristic_configuration_uuid;
use device_bluetooth_s1::bluetooth_gatt_service::GattErrorCode;
use device_bluetooth_s1::bluetooth_remote_gatt_descriptor::BluetoothRemoteGattDescriptor;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

use crate::bluetooth_gatt_notify_session::{BluetoothGattNotifySession, Id};
use crate::bluetooth_remote_gatt_service::BluetoothRemoteGattService;

/// `BluetoothRemoteGattCharacteristic::WriteType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WriteType {
    WithResponse,
    WithoutResponse,
}

/// `BluetoothRemoteGattCharacteristic::ValueCallback`. The error is `None`
/// when the read succeeded, and then the value may be used.
pub type ValueCallback = Box<dyn FnOnce(Option<GattErrorCode>, &[u8])>;

/// `BluetoothRemoteGattCharacteristic::NotifySessionCallback`.
pub type NotifySessionCallback = Box<dyn FnOnce(BluetoothGattNotifySession)>;

/// A callback without arguments, such as `base::OnceClosure`.
pub type OnceClosure = Box<dyn FnOnce()>;

/// The error callback, as in `device::BluetoothGattService::ErrorCallback`.
pub type ErrorCallback = Box<dyn FnOnce(GattErrorCode)>;

/// A descriptor that the characteristic owns, shared with the platform.
pub type DescriptorHandle = Rc<RefCell<dyn BluetoothRemoteGattDescriptor>>;

/// The pure virtual methods of `BluetoothRemoteGattCharacteristic`, which a
/// platform implements. The platform also implements the identifier, UUID,
/// properties and permissions of [`BluetoothGattCharacteristic`].
///
/// The methods take `&self`, so that the platform can keep its state in a
/// `RefCell`. The base class never holds a borrow of its own state while it
/// calls the platform, so a platform callback may call back into the
/// characteristic.
pub trait BluetoothRemoteGattCharacteristicPlatform: BluetoothGattCharacteristic {
    /// `GetValue()`: a copy of the cached value. The C++ returns a reference.
    fn get_value(&self) -> Vec<u8>;

    /// `GetService()`: the service this characteristic belongs to.
    fn get_service(&self) -> Option<BluetoothRemoteGattService>;

    /// `ReadRemoteCharacteristic(callback)`.
    fn read_remote_characteristic(&self, callback: ValueCallback);

    /// `WriteRemoteCharacteristic(value, write_type, callback, error_callback)`.
    fn write_remote_characteristic(
        &self,
        value: &[u8],
        write_type: WriteType,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `DeprecatedWriteRemoteCharacteristic(value, callback, error_callback)`.
    fn deprecated_write_remote_characteristic(
        &self,
        value: &[u8],
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `PrepareWriteRemoteCharacteristic(value, callback, error_callback)`.
    fn prepare_write_remote_characteristic(
        &self,
        value: &[u8],
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `SubscribeToNotifications(ccc_descriptor, notification_type, callback,
    /// error_callback)`. The platform writes the Client Characteristic
    /// Configuration descriptor. The C++ also has this method without the
    /// notification type on Linux; the base class gives the type that
    /// ChromeOS computes, and a platform on Linux can ignore it.
    ///
    /// The platform calls `callback` or `error_callback` once, later.
    fn subscribe_to_notifications(
        &self,
        ccc_descriptor: DescriptorHandle,
        notification_type: NotificationType,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `UnsubscribeFromNotifications(ccc_descriptor, callback, error_callback)`.
    fn unsubscribe_from_notifications(
        &self,
        ccc_descriptor: DescriptorHandle,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );
}

/// The `CommandType` of a notification command: the kind of the command that
/// ran before, which the next command gets as its status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommandType {
    None,
    Start,
    Stop,
}

/// `CommandStatus`: what the previous command did. It is passed to the next
/// command when that one is run after the previous one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CommandStatus {
    command_type: CommandType,
    error_code: Option<GattErrorCode>,
}

impl CommandStatus {
    fn new(command_type: CommandType, error_code: Option<GattErrorCode>) -> Self {
        Self {
            command_type,
            error_code,
        }
    }
}

impl Default for CommandStatus {
    /// `CommandStatus()`: kind `kNone` and no error.
    fn default() -> Self {
        Self::new(CommandType::None, None)
    }
}

/// The part of a command that runs it. It takes the status of the previous
/// command. A command runs at most once.
type ExecuteFn = Box<dyn FnOnce(CommandStatus)>;

/// The part of a command that runs when the characteristic is deleted.
type CancelFn = Box<dyn FnOnce()>;

/// `BluetoothRemoteGattCharacteristic::NotifySessionCommand`: a start or stop
/// of a notification session, waiting in the queue.
struct NotifySessionCommand {
    /// `execute_callback_`. Taken when the command runs.
    execute: Option<ExecuteFn>,
    /// `cancel_callback_`. Taken when the command is cancelled.
    cancel: Option<CancelFn>,
}

impl NotifySessionCommand {
    /// `Cancel()`: runs the cancel part. The C++ calls it only when the
    /// characteristic is destroyed.
    fn cancel(mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
    }
}

/// The state of the characteristic. Callbacks reach it through a `Weak`.
pub(crate) struct Core {
    platform: Rc<dyn BluetoothRemoteGattCharacteristicPlatform>,
    /// `descriptors_`, ordered by identifier as the C++ `flat_map` is.
    descriptors: BTreeMap<String, DescriptorHandle>,
    /// The queue on which the C++ `SingleThreadTaskRunner::GetCurrentDefault()`
    /// posts.
    queue: TaskQueue,
    /// `pending_notify_commands_`. The front is running, or waiting to run.
    pending_notify_commands: VecDeque<NotifySessionCommand>,
    /// `notify_command_running_`.
    notify_command_running: bool,
    /// `notify_sessions_`: the ids of the active sessions.
    notify_sessions: BTreeSet<Id>,
}

impl Drop for Core {
    /// `~BluetoothRemoteGattCharacteristic()`: cancels the pending commands,
    /// front first.
    fn drop(&mut self) {
        while let Some(command) = self.pending_notify_commands.pop_front() {
            command.cancel();
        }
    }
}

/// `device::BluetoothRemoteGattCharacteristic`: a characteristic of a remote
/// GATT service. Cloning it gives another handle to the same characteristic.
#[derive(Clone)]
pub struct BluetoothRemoteGattCharacteristic {
    core: Rc<RefCell<Core>>,
}

/// `base::WeakPtr<BluetoothRemoteGattCharacteristic>`.
#[derive(Clone)]
pub struct WeakBluetoothRemoteGattCharacteristic {
    core: Weak<RefCell<Core>>,
}

impl WeakBluetoothRemoteGattCharacteristic {
    /// Makes a weak pointer from the weak handle of the state.
    pub(crate) fn new(core: Weak<RefCell<Core>>) -> Self {
        Self { core }
    }

    /// `WeakPtr::get()`: the characteristic, or `None` once it is deleted.
    pub fn upgrade(&self) -> Option<BluetoothRemoteGattCharacteristic> {
        self.core
            .upgrade()
            .map(|core| BluetoothRemoteGattCharacteristic { core })
    }
}

/// The descriptors with the given UUID, in identifier order.
fn descriptors_by_uuid(core: &Rc<RefCell<Core>>, uuid: &BluetoothUuid) -> Vec<DescriptorHandle> {
    let descriptors: Vec<DescriptorHandle> = core.borrow().descriptors.values().cloned().collect();
    descriptors
        .into_iter()
        .filter(|descriptor| descriptor.borrow().get_uuid() == *uuid)
        .collect()
}

/// `IsNotificationTypeSupported(notification_type)`: whether the properties
/// allow the requested notification type. `None` allows either.
fn is_notification_type_supported(
    properties: Properties,
    notification_type: Option<NotificationType>,
) -> bool {
    let has_notify = properties & PROPERTY_NOTIFY != 0;
    let has_indicate = properties & PROPERTY_INDICATE != 0;
    match notification_type {
        None => has_notify || has_indicate,
        Some(NotificationType::Notification) => has_notify,
        Some(NotificationType::Indication) => has_indicate,
        // The C++ logs a warning here.
        Some(NotificationType::None) => false,
    }
}

/// Posts `f` to the queue of the characteristic. `f` gets the weak pointer.
fn post(core: &Rc<RefCell<Core>>, f: impl FnOnce(Weak<RefCell<Core>>) + 'static) {
    let queue = core.borrow().queue.clone();
    let weak = Rc::downgrade(core);
    let _ = queue.post(move || f(weak));
}

/// Runs the first command of the queue with `status`. The command is taken
/// out of its slot first, so no borrow is held while it runs.
fn execute_front(weak: &Weak<RefCell<Core>>, status: CommandStatus) {
    let Some(core) = weak.upgrade() else {
        return;
    };
    let execute = core
        .borrow_mut()
        .pending_notify_commands
        .front_mut()
        .and_then(|command| command.execute.take());
    drop(core);
    if let Some(execute) = execute {
        execute(status);
    }
}

/// Adds a command to the queue, and runs it at once when nothing else runs.
fn enqueue(core: &Rc<RefCell<Core>>, command: NotifySessionCommand) {
    let start_now = {
        let mut state = core.borrow_mut();
        state.pending_notify_commands.push_back(command);
        if !state.notify_command_running && state.pending_notify_commands.len() == 1 {
            state.notify_command_running = true;
            true
        } else {
            false
        }
    };
    if start_now {
        execute_front(&Rc::downgrade(core), CommandStatus::default());
    }
}

/// The error callback of a start. The execute part and the cancel part share
/// it, as the two halves of `base::SplitOnceCallback` do, and only the first of
/// them to run takes it out.
type ErrorSlot = Rc<RefCell<Option<ErrorCallback>>>;

/// The callback of a stop, shared in the same way.
type OnceSlot = Rc<RefCell<Option<OnceClosure>>>;

/// Takes the error callback out of its slot, if it is still there.
fn take_error(slot: &ErrorSlot) -> Option<ErrorCallback> {
    slot.borrow_mut().take()
}

/// Takes the callback out of its slot, if it is still there.
fn take_once(slot: &OnceSlot) -> Option<OnceClosure> {
    slot.borrow_mut().take()
}

/// `StartNotifySessionInternal`.
fn start_notify_session_internal(
    core: &Rc<RefCell<Core>>,
    notification_type: Option<NotificationType>,
    callback: NotifySessionCallback,
    error_callback: ErrorCallback,
) {
    let slot: ErrorSlot = Rc::new(RefCell::new(Some(error_callback)));
    let execute_slot = Rc::clone(&slot);
    let cancel_slot = slot;
    let execute_weak = Rc::downgrade(core);
    let execute: ExecuteFn = Box::new(move |previous: CommandStatus| {
        execute_start_notify_session(
            &execute_weak,
            notification_type,
            callback,
            execute_slot,
            previous,
        );
    });
    let cancel: CancelFn = Box::new(move || {
        if let Some(error_callback) = take_error(&cancel_slot) {
            error_callback(GattErrorCode::Failed);
        }
    });
    enqueue(
        core,
        NotifySessionCommand {
            execute: Some(execute),
            cancel: Some(cancel),
        },
    );
}

/// `ExecuteStartNotifySession`: runs one start command.
fn execute_start_notify_session(
    weak: &Weak<RefCell<Core>>,
    notification_type: Option<NotificationType>,
    callback: NotifySessionCallback,
    error_slot: ErrorSlot,
    previous_command: CommandStatus,
) {
    // If the command before this one started a session, this command gets the
    // same result.
    if previous_command.command_type == CommandType::Start {
        let Some(core) = weak.upgrade() else {
            return;
        };
        match previous_command.error_code {
            None => post(&core, move |weak| {
                on_start_notify_session_success(&weak, callback);
            }),
            Some(error) => post(&core, move |weak| {
                on_start_notify_session_error(&weak, error_slot, error);
            }),
        }
        return;
    }
    let Some(core) = weak.upgrade() else {
        return;
    };
    let platform = core.borrow().platform.clone();
    let properties = platform.get_properties();
    if !is_notification_type_supported(properties, notification_type) {
        // The C++ logs an error here.
        post(&core, move |weak| {
            on_start_notify_session_error(&weak, error_slot, GattErrorCode::NotSupported);
        });
        return;
    }

    // If the characteristic is already notifying, the success callback
    // creates a session for the caller, and no subscription is needed.
    if !core.borrow().notify_sessions.is_empty() {
        post(&core, move |weak| {
            on_start_notify_session_success(&weak, callback);
        });
        return;
    }

    // Find the Client Characteristic Configuration descriptor.
    let ccc_descriptors = descriptors_by_uuid(&core, client_characteristic_configuration_uuid());
    let ccc_descriptor = match <[DescriptorHandle; 1]>::try_from(ccc_descriptors) {
        Ok([descriptor]) => descriptor,
        Err(found) => {
            // The C++ logs how many were found.
            let error = if found.is_empty() {
                GattErrorCode::NotSupported
            } else {
                GattErrorCode::Failed
            };
            post(&core, move |weak| {
                on_start_notify_session_error(&weak, error_slot, error);
            });
            return;
        }
    };

    // The C++ takes the type from the properties when the caller gave none,
    // as ChromeOS does.
    let notification_type = notification_type.unwrap_or(if properties & PROPERTY_NOTIFY != 0 {
        NotificationType::Notification
    } else {
        NotificationType::Indication
    });
    drop(core);

    let success_weak = weak.clone();
    let success: OnceClosure = Box::new(move || {
        on_start_notify_session_success(&success_weak, callback);
    });
    let error_weak = weak.clone();
    let error: ErrorCallback = Box::new(move |error| {
        on_start_notify_session_error(&error_weak, error_slot, error);
    });
    platform.subscribe_to_notifications(ccc_descriptor, notification_type, success, error);
}

/// `OnStartNotifySessionSuccess`: makes the session, and starts the next
/// command.
fn on_start_notify_session_success(weak: &Weak<RefCell<Core>>, callback: NotifySessionCallback) {
    let Some(core) = weak.upgrade() else {
        return;
    };
    let popped = core.borrow_mut().pending_notify_commands.pop_front();
    drop(popped);
    let queue = core.borrow().queue.clone();
    let session = BluetoothGattNotifySession::new(
        WeakBluetoothRemoteGattCharacteristic::new(weak.clone()),
        queue,
    );
    core.borrow_mut()
        .notify_sessions
        .insert(session.unique_id());
    // The callback runs with no borrow held. It may delete the characteristic.
    drop(core);
    callback(session);
    continue_after_command(weak, CommandType::Start, None);
}

/// `OnStartNotifySessionError`: runs the error callback, and starts the next
/// command with the error.
fn on_start_notify_session_error(
    weak: &Weak<RefCell<Core>>,
    error_slot: ErrorSlot,
    error: GattErrorCode,
) {
    let Some(core) = weak.upgrade() else {
        return;
    };
    let popped = core.borrow_mut().pending_notify_commands.pop_front();
    drop(popped);
    let error_callback = take_error(&error_slot);
    drop(core);
    if let Some(error_callback) = error_callback {
        error_callback(error);
    }
    continue_after_command(weak, CommandType::Start, Some(error));
}

/// `StopNotifySession(session, callback)`.
fn stop_notify_session(core: &Rc<RefCell<Core>>, session: Id, callback: OnceClosure) {
    let slot: OnceSlot = Rc::new(RefCell::new(Some(callback)));
    let execute_slot = Rc::clone(&slot);
    let cancel_slot = slot;
    let execute_weak = Rc::downgrade(core);
    let execute: ExecuteFn = Box::new(move |_previous: CommandStatus| {
        execute_stop_notify_session(&execute_weak, session, execute_slot);
    });
    let cancel: CancelFn = Box::new(move || {
        if let Some(callback) = take_once(&cancel_slot) {
            callback();
        }
    });
    enqueue(
        core,
        NotifySessionCommand {
            execute: Some(execute),
            cancel: Some(cancel),
        },
    );
}

/// `ExecuteStopNotifySession`: runs one stop command.
fn execute_stop_notify_session(weak: &Weak<RefCell<Core>>, session: Id, slot: OnceSlot) {
    let Some(core) = weak.upgrade() else {
        return;
    };
    // A session that does not belong to this characteristic is an error at
    // once.
    if !core.borrow().notify_sessions.contains(&session) {
        post(&core, move |weak| {
            on_stop_notify_session_error(&weak, session, slot, GattErrorCode::Failed);
        });
        return;
    }
    // Other sessions remain, so notifications go on.
    if core.borrow().notify_sessions.len() > 1 {
        post(&core, move |weak| {
            on_stop_notify_session_success(&weak, session, slot);
        });
        return;
    }
    let ccc_descriptors = descriptors_by_uuid(&core, client_characteristic_configuration_uuid());
    let ccc_descriptor = match <[DescriptorHandle; 1]>::try_from(ccc_descriptors) {
        Ok([descriptor]) => descriptor,
        Err(_) => {
            // The C++ logs how many were found.
            post(&core, move |weak| {
                on_stop_notify_session_error(&weak, session, slot, GattErrorCode::Failed);
            });
            return;
        }
    };
    let platform = core.borrow().platform.clone();
    drop(core);

    let success_weak = weak.clone();
    let success_slot = Rc::clone(&slot);
    let success: OnceClosure = Box::new(move || {
        on_stop_notify_session_success(&success_weak, session, success_slot);
    });
    let error_weak = weak.clone();
    let error: ErrorCallback = Box::new(move |error| {
        on_stop_notify_session_error(&error_weak, session, slot, error);
    });
    platform.unsubscribe_from_notifications(ccc_descriptor, success, error);
}

/// `OnStopNotifySessionSuccess`: removes the session, runs the callback, and
/// starts the next command.
fn on_stop_notify_session_success(weak: &Weak<RefCell<Core>>, session: Id, slot: OnceSlot) {
    let Some(core) = weak.upgrade() else {
        return;
    };
    let popped = core.borrow_mut().pending_notify_commands.pop_front();
    drop(popped);
    core.borrow_mut().notify_sessions.remove(&session);
    let callback = take_once(&slot);
    drop(core);
    if let Some(callback) = callback {
        callback();
    }
    continue_after_command(weak, CommandType::Stop, None);
}

/// `OnStopNotifySessionError`: removes the session, runs the callback, and
/// starts the next command with the error.
fn on_stop_notify_session_error(
    weak: &Weak<RefCell<Core>>,
    session: Id,
    slot: OnceSlot,
    error: GattErrorCode,
) {
    let Some(core) = weak.upgrade() else {
        return;
    };
    let popped = core.borrow_mut().pending_notify_commands.pop_front();
    drop(popped);
    core.borrow_mut().notify_sessions.remove(&session);
    let callback = take_once(&slot);
    drop(core);
    if let Some(callback) = callback {
        callback();
    }
    continue_after_command(weak, CommandType::Stop, Some(error));
}

/// The end of a start or a stop: starts the next command, with the status of
/// this one, unless the characteristic is gone.
fn continue_after_command(
    weak: &Weak<RefCell<Core>>,
    command_type: CommandType,
    error: Option<GattErrorCode>,
) {
    let Some(core) = weak.upgrade() else {
        return;
    };
    let has_next = {
        let mut state = core.borrow_mut();
        state.notify_command_running = false;
        if state.pending_notify_commands.is_empty() {
            false
        } else {
            state.notify_command_running = true;
            true
        }
    };
    drop(core);
    if has_next {
        execute_front(weak, CommandStatus::new(command_type, error));
    }
}

impl BluetoothRemoteGattCharacteristic {
    /// The constructor of the base class, which the platform classes call.
    /// The queue plays the role of the current default task runner.
    pub fn new(
        platform: Rc<dyn BluetoothRemoteGattCharacteristicPlatform>,
        queue: TaskQueue,
    ) -> Self {
        Self {
            core: Rc::new(RefCell::new(Core {
                platform,
                descriptors: BTreeMap::new(),
                queue,
                pending_notify_commands: VecDeque::new(),
                notify_command_running: false,
                notify_sessions: BTreeSet::new(),
            })),
        }
    }

    /// The platform of this characteristic.
    fn platform(&self) -> Rc<dyn BluetoothRemoteGattCharacteristicPlatform> {
        self.core.borrow().platform.clone()
    }

    /// `GetValue()`: a copy of the cached value.
    pub fn get_value(&self) -> Vec<u8> {
        self.platform().get_value()
    }

    /// `GetService()`: the service that this characteristic belongs to.
    pub fn get_service(&self) -> Option<BluetoothRemoteGattService> {
        self.platform().get_service()
    }

    /// `GetDescriptors()`: the descriptors, in identifier order.
    pub fn get_descriptors(&self) -> Vec<DescriptorHandle> {
        self.core.borrow().descriptors.values().cloned().collect()
    }

    /// `GetDescriptor(identifier)`: the descriptor with that identifier.
    pub fn get_descriptor(&self, identifier: &str) -> Option<DescriptorHandle> {
        self.core.borrow().descriptors.get(identifier).cloned()
    }

    /// `GetDescriptorsByUUID(uuid)`: the descriptors that have the UUID. There
    /// may be several.
    pub fn get_descriptors_by_uuid(&self, uuid: &BluetoothUuid) -> Vec<DescriptorHandle> {
        descriptors_by_uuid(&self.core, uuid)
    }

    /// `AddDescriptor(descriptor)`: adds a descriptor under its identifier.
    /// Returns false for a null descriptor, or when the identifier is taken.
    pub fn add_descriptor(&self, descriptor: Option<DescriptorHandle>) -> bool {
        let Some(descriptor) = descriptor else {
            return false;
        };
        let identifier = descriptor.borrow().get_identifier();
        let mut state = self.core.borrow_mut();
        if state.descriptors.contains_key(&identifier) {
            return false;
        }
        state.descriptors.insert(identifier, descriptor);
        true
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> WeakBluetoothRemoteGattCharacteristic {
        WeakBluetoothRemoteGattCharacteristic::new(Rc::downgrade(&self.core))
    }

    /// `IsNotifying()`: true while at least one notification session is
    /// active.
    pub fn is_notifying(&self) -> bool {
        !self.core.borrow().notify_sessions.is_empty()
    }

    /// `StartNotifySession(callback, error_callback)`: starts a session. The
    /// notification type is chosen from the properties.
    pub fn start_notify_session(
        &self,
        callback: NotifySessionCallback,
        error_callback: ErrorCallback,
    ) {
        start_notify_session_internal(&self.core, None, callback, error_callback);
    }

    /// `StartNotifySession(notification_type, callback, error_callback)`: the
    /// ChromeOS overload, which asks for notifications or for indications.
    pub fn start_notify_session_with_type(
        &self,
        notification_type: NotificationType,
        callback: NotifySessionCallback,
        error_callback: ErrorCallback,
    ) {
        start_notify_session_internal(
            &self.core,
            Some(notification_type),
            callback,
            error_callback,
        );
    }

    /// `ReadRemoteCharacteristic(callback)`.
    pub fn read_remote_characteristic(&self, callback: ValueCallback) {
        self.platform().read_remote_characteristic(callback);
    }

    /// `WriteRemoteCharacteristic(value, write_type, callback, error_callback)`.
    pub fn write_remote_characteristic(
        &self,
        value: &[u8],
        write_type: WriteType,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        self.platform()
            .write_remote_characteristic(value, write_type, callback, error_callback);
    }

    /// `DeprecatedWriteRemoteCharacteristic(value, callback, error_callback)`.
    pub fn deprecated_write_remote_characteristic(
        &self,
        value: &[u8],
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        self.platform()
            .deprecated_write_remote_characteristic(value, callback, error_callback);
    }

    /// `PrepareWriteRemoteCharacteristic(value, callback, error_callback)`.
    pub fn prepare_write_remote_characteristic(
        &self,
        value: &[u8],
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        self.platform()
            .prepare_write_remote_characteristic(value, callback, error_callback);
    }

    /// `StopNotifySession(session, callback)`. Called from
    /// `BluetoothGattNotifySession::Stop`.
    pub(crate) fn stop_notify_session(&self, session: Id, callback: OnceClosure) {
        stop_notify_session(&self.core, session, callback);
    }
}

impl BluetoothGattCharacteristic for BluetoothRemoteGattCharacteristic {
    fn get_identifier(&self) -> String {
        self.platform().get_identifier()
    }

    fn get_uuid(&self) -> BluetoothUuid {
        self.platform().get_uuid()
    }

    fn get_properties(&self) -> Properties {
        self.platform().get_properties()
    }

    fn get_permissions(&self) -> Permissions {
        self.platform().get_permissions()
    }
}

#[cfg(test)]
mod tests;
