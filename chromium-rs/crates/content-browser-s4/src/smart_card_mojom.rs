// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `services/device/public/mojom/smart_card.mojom` that the
//! emulation classes use, as Rust types.
//!
//! No crate has the generated types of that file. The enums and the
//! interfaces are written here by hand, with the names of the mojom. The
//! payload structs that the emulation classes only pass on are associated
//! types of [`SmartCardTypes`]. A union of `SmartCardError` with a payload is
//! a `Result`, and its `success` arm is the `Ok` value.

use chromium_mojom::bindings::{PendingRemote, Remote};

/// `device::mojom::SmartCardSuccess`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmartCardSuccess {
    Ok,
}

/// `device::mojom::SmartCardError`.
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

/// `device::mojom::SmartCardResult`.
pub type SmartCardResult = Result<SmartCardSuccess, SmartCardError>;

/// `device::mojom::SmartCardDataResult`: the data of a reply.
pub type SmartCardDataResult = Result<Vec<u8>, SmartCardError>;

/// `device::mojom::SmartCardListReadersResult`.
pub type SmartCardListReadersResult = Result<Vec<String>, SmartCardError>;

/// `device::mojom::SmartCardConnectSuccess`.
pub struct SmartCardConnectSuccess<T: SmartCardTypes> {
    /// The connection, as a pending remote.
    pub connection: PendingRemote<dyn SmartCardConnection<T>>,
    /// The protocol that is in use.
    pub active_protocol: T::Protocol,
}

/// `device::mojom::SmartCardConnectResult`.
pub type SmartCardConnectResult<T> = Result<SmartCardConnectSuccess<T>, SmartCardError>;

/// `device::mojom::SmartCardStatusChangeResult`.
pub type SmartCardStatusChangeResult<T> =
    Result<Vec<<T as SmartCardTypes>::ReaderStateOut>, SmartCardError>;

/// `device::mojom::SmartCardStatusResult`.
pub type SmartCardStatusResult<T> = Result<<T as SmartCardTypes>::Status, SmartCardError>;

/// `device::mojom::SmartCardTransactionResult`: the transaction, as a pending
/// remote.
pub type SmartCardTransactionResult<T> =
    Result<PendingRemote<dyn SmartCardTransaction<T>>, SmartCardError>;

/// `device::mojom::SmartCardCreateContextResult`.
pub type SmartCardCreateContextResult<T> =
    Result<PendingRemote<dyn SmartCardContext<T>>, SmartCardError>;

/// The payload structs that the emulation classes pass on without reading.
/// The generated types of the mojom take the place of these associated types.
pub trait SmartCardTypes: 'static {
    /// `device::mojom::SmartCardShareMode`.
    type ShareMode: 'static;
    /// `device::mojom::SmartCardProtocols`.
    type Protocols: 'static;
    /// `device::mojom::SmartCardProtocol`.
    type Protocol: Clone + 'static;
    /// `device::mojom::SmartCardDisposition`.
    type Disposition: 'static;
    /// `device::mojom::SmartCardReaderStateIn`.
    type ReaderStateIn: 'static;
    /// `device::mojom::SmartCardReaderStateOut`.
    type ReaderStateOut: 'static;
    /// `device::mojom::SmartCardStatus`.
    type Status: 'static;
}

/// A callback of a mojom method: `base::OnceCallback<void(Result)>`.
pub type Callback<R> = Box<dyn FnOnce(R)>;

/// `device::mojom::SmartCardContextReleaseObserver`.
pub trait SmartCardContextReleaseObserver<T: SmartCardTypes> {
    /// `DidRelease`.
    fn did_release(&self, result: SmartCardResult);
}

/// `device::mojom::SmartCardTransaction`.
pub trait SmartCardTransaction<T: SmartCardTypes> {
    /// `EndTransaction`.
    fn end_transaction(&self, disposition: T::Disposition);
}

/// `device::mojom::SmartCardConnection`.
pub trait SmartCardConnection<T: SmartCardTypes> {
    /// `Disconnect`.
    fn disconnect(&self, disposition: T::Disposition, callback: Callback<SmartCardResult>);
    /// `Transmit`.
    fn transmit(
        &self,
        protocol: T::Protocol,
        data: Vec<u8>,
        callback: Callback<SmartCardDataResult>,
    );
    /// `Control`.
    fn control(&self, control_code: u32, data: Vec<u8>, callback: Callback<SmartCardDataResult>);
    /// `GetAttrib`.
    fn get_attrib(&self, id: u32, callback: Callback<SmartCardDataResult>);
    /// `SetAttrib`.
    fn set_attrib(&self, id: u32, data: Vec<u8>, callback: Callback<SmartCardResult>);
    /// `Status`.
    fn status(&self, callback: Callback<SmartCardStatusResult<T>>);
    /// `BeginTransaction`.
    fn begin_transaction(&self, callback: Callback<SmartCardTransactionResult<T>>);
}

/// `device::mojom::SmartCardContext`.
pub trait SmartCardContext<T: SmartCardTypes> {
    /// `ListReaders`.
    fn list_readers(&self, callback: Callback<SmartCardListReadersResult>);
    /// `GetStatusChange`.
    fn get_status_change(
        &self,
        timeout: chromium_base::time::TimeDelta,
        reader_states: Vec<T::ReaderStateIn>,
        callback: Callback<SmartCardStatusChangeResult<T>>,
    );
    /// `Cancel`.
    fn cancel(&self, callback: Callback<SmartCardResult>);
    /// `Connect`.
    fn connect(
        &self,
        reader: String,
        share_mode: T::ShareMode,
        preferred_protocols: T::Protocols,
        callback: Callback<SmartCardConnectResult<T>>,
    );
    /// `Release`.
    fn release(&self, observer: PendingRemote<dyn SmartCardContextReleaseObserver<T>>);
}

/// `device::mojom::SmartCardContextFactory`.
pub trait SmartCardContextFactory<T: SmartCardTypes> {
    /// `CreateContext`.
    fn create_context(&self, callback: Callback<SmartCardCreateContextResult<T>>);
}

/// Posts `call` to the observer of a release, as `mojo::Remote::operator->`.
pub fn call_did_release<T: SmartCardTypes>(
    observer: &Remote<dyn SmartCardContextReleaseObserver<T>>,
    result: SmartCardResult,
) {
    observer.call(move |observer| observer.did_release(result));
}
