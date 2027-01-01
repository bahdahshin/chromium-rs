// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/smart_card/emulation/smart_card_emulation_manager.h`,
//! an interface header: the trait [`SmartCardEmulationManager`] with one method
//! for each `On...` call, as the pure virtual methods of the C++ class.
//!
//! The types of `device::mojom` from `services/device/public/mojom/smart_card.mojom`
//! are not in `chromium-mojom`, so the module [`device_mojom`] holds them, with
//! the fields and the values of the mojom file. The mojom unions become Rust
//! enums. A `pending_remote` becomes a `PendingRemote`, and a
//! `pending_associated_remote` becomes a `PendingRemote` too, since the
//! bindings of this crate have no associated interfaces.

use chromium_base::time::TimeDelta;

/// `device::mojom`, the smart card types that the header names.
pub mod device_mojom {
    use chromium_base::time::TimeDelta;
    use chromium_mojom::bindings::PendingRemote;

    /// `CreateContextCallback` of `SmartCardContextFactory`.
    pub type CreateContextCallback = Box<dyn FnOnce(SmartCardCreateContextResult)>;
    /// `ListReadersCallback` of `SmartCardContext`.
    pub type ListReadersCallback = Box<dyn FnOnce(SmartCardListReadersResult)>;
    /// `GetStatusChangeCallback` of `SmartCardContext`.
    pub type GetStatusChangeCallback = Box<dyn FnOnce(SmartCardStatusChangeResult)>;
    /// `CancelCallback` of `SmartCardContext`.
    pub type CancelCallback = Box<dyn FnOnce(SmartCardResult)>;
    /// `ConnectCallback` of `SmartCardContext`.
    pub type ConnectCallback = Box<dyn FnOnce(SmartCardConnectResult)>;
    /// `DisconnectCallback` of `SmartCardConnection`.
    pub type DisconnectCallback = Box<dyn FnOnce(SmartCardResult)>;
    /// `ControlCallback` of `SmartCardConnection`.
    pub type ControlCallback = Box<dyn FnOnce(SmartCardDataResult)>;
    /// `GetAttribCallback` of `SmartCardConnection`.
    pub type GetAttribCallback = Box<dyn FnOnce(SmartCardDataResult)>;
    /// `TransmitCallback` of `SmartCardConnection`.
    pub type TransmitCallback = Box<dyn FnOnce(SmartCardDataResult)>;
    /// `StatusCallback` of `SmartCardConnection`.
    pub type StatusCallback = Box<dyn FnOnce(SmartCardStatusResult)>;
    /// `SetAttribCallback` of `SmartCardConnection`.
    pub type SetAttribCallback = Box<dyn FnOnce(SmartCardResult)>;
    /// `BeginTransactionCallback` of `SmartCardConnection`.
    pub type BeginTransactionCallback = Box<dyn FnOnce(SmartCardTransactionResult)>;
    /// `EndTransactionCallback` of `SmartCardTransaction`.
    pub type EndTransactionCallback = Box<dyn FnOnce(SmartCardResult)>;

    /// `SmartCardSuccess`, which has the single value `kOk`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum SmartCardSuccess {
        #[default]
        Ok,
    }

    /// `SmartCardError`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum SmartCardError {
        RemovedCard,
        ResetCard,
        UnpoweredCard,
        UnresponsiveCard,
        UnsupportedCard,
        ReaderUnavailable,
        SharingViolation,
        NotTransacted,
        NoSmartcard,
        ProtoMismatch,
        SystemCancelled,
        NotReady,
        Cancelled,
        InsufficientBuffer,
        InvalidHandle,
        InvalidParameter,
        InvalidValue,
        NoMemory,
        Timeout,
        UnknownReader,
        UnsupportedFeature,
        NoReadersAvailable,
        ServiceStopped,
        NoService,
        CommError,
        InternalError,
        UnknownCard,
        ServerTooBusy,
        Unexpected,
        Shutdown,
        Unknown,
        PermissionDenied,
    }

    /// `SmartCardResult`, a union of a success and an error.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum SmartCardResult {
        Success(SmartCardSuccess),
        Error(SmartCardError),
    }

    /// `SmartCardShareMode`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum SmartCardShareMode {
        Shared,
        Exclusive,
        Direct,
    }

    /// `SmartCardProtocol`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum SmartCardProtocol {
        #[default]
        Undefined,
        T0,
        T1,
        Raw,
    }

    /// `SmartCardDisposition`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum SmartCardDisposition {
        Leave,
        Reset,
        Unpower,
        Eject,
    }

    /// `SmartCardConnectionState`. The first value is the default of the mojom.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum SmartCardConnectionState {
        #[default]
        Absent,
        Present,
        Swallowed,
        Powered,
        Negotiable,
        Specific,
    }

    /// `SmartCardReaderStateFlags`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SmartCardReaderStateFlags {
        pub unaware: bool,
        pub ignore: bool,
        pub changed: bool,
        pub unknown: bool,
        pub unavailable: bool,
        pub empty: bool,
        pub present: bool,
        pub exclusive: bool,
        pub inuse: bool,
        pub mute: bool,
        pub unpowered: bool,
    }

    /// `SmartCardReaderStateIn`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct SmartCardReaderStateIn {
        pub reader: String,
        pub current_state: SmartCardReaderStateFlags,
        pub current_count: u16,
    }

    /// `SmartCardReaderStateOut`. The answer to reset is bytes.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct SmartCardReaderStateOut {
        pub reader: String,
        pub event_state: SmartCardReaderStateFlags,
        pub event_count: u16,
        pub answer_to_reset: Vec<u8>,
    }

    /// `SmartCardProtocols`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SmartCardProtocols {
        pub t0: bool,
        pub t1: bool,
        pub raw: bool,
    }

    /// `SmartCardStatus`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct SmartCardStatus {
        pub reader_name: String,
        pub state: SmartCardConnectionState,
        pub protocol: SmartCardProtocol,
        pub answer_to_reset: Vec<u8>,
    }

    /// `SmartCardStatusChangeResult`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum SmartCardStatusChangeResult {
        ReaderStates(Vec<SmartCardReaderStateOut>),
        Error(SmartCardError),
    }

    /// `SmartCardListReadersResult`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum SmartCardListReadersResult {
        Readers(Vec<String>),
        Error(SmartCardError),
    }

    /// `SmartCardCreateContextResult`.
    pub enum SmartCardCreateContextResult {
        Context(PendingRemote<dyn SmartCardContext>),
        Error(SmartCardError),
    }

    /// `SmartCardConnectSuccess`.
    pub struct SmartCardConnectSuccess {
        pub connection: PendingRemote<dyn SmartCardConnection>,
        pub active_protocol: SmartCardProtocol,
    }

    /// `SmartCardConnectResult`.
    pub enum SmartCardConnectResult {
        Success(SmartCardConnectSuccess),
        Error(SmartCardError),
    }

    /// `SmartCardDataResult`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum SmartCardDataResult {
        Data(Vec<u8>),
        Error(SmartCardError),
    }

    /// `SmartCardStatusResult`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum SmartCardStatusResult {
        Status(SmartCardStatus),
        Error(SmartCardError),
    }

    /// `SmartCardTransactionResult`.
    pub enum SmartCardTransactionResult {
        Transaction(PendingRemote<dyn SmartCardTransaction>),
        Error(SmartCardError),
    }

    /// `SmartCardContextReleaseObserver`.
    pub trait SmartCardContextReleaseObserver {
        /// `DidRelease(SmartCardResult result)`.
        fn did_release(&self, result: SmartCardResult);
    }

    /// `SmartCardContext`.
    pub trait SmartCardContext {
        /// `ListReaders() => (SmartCardListReadersResult result)`.
        fn list_readers(&self, callback: ListReadersCallback);
        /// `GetStatusChange(timeout, reader_states)`.
        fn get_status_change(
            &self,
            timeout: TimeDelta,
            reader_states: Vec<SmartCardReaderStateIn>,
            callback: GetStatusChangeCallback,
        );
        /// `Cancel() => (SmartCardResult result)`.
        fn cancel(&self, callback: CancelCallback);
        /// `Connect(reader, share_mode, preferred_protocols)`.
        fn connect(
            &self,
            reader: String,
            share_mode: SmartCardShareMode,
            preferred_protocols: SmartCardProtocols,
            callback: ConnectCallback,
        );
        /// `Release(pending_remote<SmartCardContextReleaseObserver> observer)`.
        fn release(&self, observer: PendingRemote<dyn SmartCardContextReleaseObserver>);
    }

    /// `SmartCardConnection`.
    pub trait SmartCardConnection {
        /// `Disconnect(disposition)`.
        fn disconnect(&self, disposition: SmartCardDisposition, callback: DisconnectCallback);
        /// `Transmit(protocol, data)`.
        fn transmit(&self, protocol: SmartCardProtocol, data: Vec<u8>, callback: TransmitCallback);
        /// `Control(control_code, data)`.
        fn control(&self, control_code: u32, data: Vec<u8>, callback: ControlCallback);
        /// `GetAttrib(id)`.
        fn get_attrib(&self, id: u32, callback: GetAttribCallback);
        /// `SetAttrib(id, data)`.
        fn set_attrib(&self, id: u32, data: Vec<u8>, callback: SetAttribCallback);
        /// `Status()`.
        fn status(&self, callback: StatusCallback);
        /// `BeginTransaction()`.
        fn begin_transaction(&self, callback: BeginTransactionCallback);
    }

    /// `SmartCardTransaction`.
    pub trait SmartCardTransaction {
        /// `EndTransaction(disposition)`.
        fn end_transaction(
            &self,
            disposition: SmartCardDisposition,
            callback: EndTransactionCallback,
        );
    }

    /// `SmartCardContextFactory`.
    pub trait SmartCardContextFactory {
        /// `CreateContext()`.
        fn create_context(&self, callback: CreateContextCallback);
    }
}

use device_mojom::{
    BeginTransactionCallback, CancelCallback, ConnectCallback, ControlCallback,
    CreateContextCallback, DisconnectCallback, EndTransactionCallback, GetAttribCallback,
    GetStatusChangeCallback, ListReadersCallback, SetAttribCallback, SmartCardDisposition,
    SmartCardProtocol, SmartCardProtocols, SmartCardReaderStateIn, SmartCardResult, StatusCallback,
    TransmitCallback,
};

/// `content::SmartCardEmulationManager`: the handlers of the smart card calls
/// of a renderer. Each method takes the ids and the arguments of one call, and
/// the callback that answers it.
pub trait SmartCardEmulationManager {
    /// `OnCreateContext(callback)`.
    fn on_create_context(&self, callback: CreateContextCallback);
    /// `OnListReaders(context_id, callback)`.
    fn on_list_readers(&self, context_id: u32, callback: ListReadersCallback);
    /// `OnGetStatusChange(context_id, timeout, reader_states, callback)`.
    fn on_get_status_change(
        &self,
        context_id: u32,
        timeout: TimeDelta,
        reader_states: Vec<SmartCardReaderStateIn>,
        callback: GetStatusChangeCallback,
    );
    /// `OnCancel(context_id, callback)`.
    fn on_cancel(&self, context_id: u32, callback: CancelCallback);
    /// `OnConnect(context_id, reader, share_mode, preferred_protocols, callback)`.
    fn on_connect(
        &self,
        context_id: u32,
        reader: &str,
        share_mode: device_mojom::SmartCardShareMode,
        preferred_protocols: Box<SmartCardProtocols>,
        callback: ConnectCallback,
    );
    /// `OnDisconnect(connection_id, disposition, callback)`.
    fn on_disconnect(
        &self,
        connection_id: u32,
        disposition: SmartCardDisposition,
        callback: DisconnectCallback,
    );
    /// `OnControl(connection_id, control_code, data, callback)`.
    fn on_control(
        &self,
        connection_id: u32,
        control_code: u32,
        data: &[u8],
        callback: ControlCallback,
    );
    /// `OnGetAttrib(connection_id, id, callback)`.
    fn on_get_attrib(&self, connection_id: u32, id: u32, callback: GetAttribCallback);
    /// `OnTransmit(connection_id, protocol, data, callback)`.
    fn on_transmit(
        &self,
        connection_id: u32,
        protocol: SmartCardProtocol,
        data: &[u8],
        callback: TransmitCallback,
    );
    /// `OnStatus(connection_id, callback)`.
    fn on_status(&self, connection_id: u32, callback: StatusCallback);
    /// `OnSetAttrib(connection_id, id, data, callback)`.
    fn on_set_attrib(&self, connection_id: u32, id: u32, data: &[u8], callback: SetAttribCallback);
    /// `OnBeginTransaction(connection_id, callback)`.
    fn on_begin_transaction(&self, connection_id: u32, callback: BeginTransactionCallback);
    /// `OnEndTransaction(connection_id, disposition, callback)`.
    fn on_end_transaction(
        &self,
        connection_id: u32,
        disposition: SmartCardDisposition,
        callback: EndTransactionCallback,
    );
    /// `OnReleaseContext(context_id, callback)`.
    fn on_release_context(&self, context_id: u32, callback: Box<dyn FnOnce(SmartCardResult)>);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trait is used as a trait object by the browser, so it must stay
    /// object safe.
    #[test]
    fn the_manager_is_object_safe() {
        fn takes_dyn(_manager: &dyn SmartCardEmulationManager) {}
        let _ = takes_dyn;
    }

    #[test]
    fn the_error_values_keep_the_mojom_order() {
        assert_eq!(device_mojom::SmartCardError::RemovedCard as u8, 0);
        assert_eq!(device_mojom::SmartCardError::PermissionDenied as u8, 31);
    }
}
