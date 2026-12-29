// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/chaps_util/chaps_slot_session.h` and `.cc`.
//!
//! The C++ loads `libchaps.so` with `dlopen`, looks up `C_GetFunctionList` with
//! `dlsym` and calls it. Safe Rust cannot do that, so the loading is the trait
//! [`ChapsLibrary`], which the caller supplies. The rest of the logic is ported:
//! the check that all six functions exist, the session flags, the reopen and
//! the close on drop.
//!
//! The PKCS #11 types are plain Rust types. A `CK_ATTRIBUTE` holds its value
//! in a `Vec<u8>`, and the library writes into that buffer.
//!
//! `base::ScopedBlockingCall` is not ported: it only marks a blocking call for
//! the task scheduler.
//!
//! The C++ does not call `dlclose` when the session cannot be opened. Here the
//! handle is dropped on those paths, and that unloads the library.

use std::rc::Rc;

use chromeos_ash_s1::logging::{LogSeverity, ScopedLogMessage};
use chromeos_ash_s14::pkcs11_definitions::{
    CKF_RW_SESSION, CKF_SERIAL_SESSION, CKR_OK, CKR_SESSION_HANDLE_INVALID,
};
use std::fmt::Write as _;

/// `CK_RV`, as the constants of `pkcs11_definitions` have it.
pub type CkRv = u32;
/// `CK_SLOT_ID`.
pub type CkSlotId = u64;
/// `CK_SESSION_HANDLE`.
pub type CkSessionHandle = u64;
/// `CK_OBJECT_HANDLE`.
pub type CkObjectHandle = u64;
/// `CK_FLAGS`.
pub type CkFlags = u64;
/// `CK_ATTRIBUTE_TYPE`.
pub type CkAttributeType = u64;

/// `CK_INVALID_HANDLE`. The value is 0 in the PKCS #11 specification; the
/// header `pkcs11t.h` is not in the source tree.
pub const CK_INVALID_HANDLE: CkSessionHandle = 0;

/// `CK_ATTRIBUTE`: the type, and the value buffer that the caller owns.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CkAttribute {
    pub attr_type: CkAttributeType,
    pub value: Vec<u8>,
}

/// `CK_MECHANISM`: the mechanism type, and its parameter bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CkMechanism {
    pub mechanism_type: u64,
    pub parameter: Vec<u8>,
}

/// `ChapsSlotSession`: one PKCS #11 session on a slot of Chaps.
pub trait ChapsSlotSession {
    /// Close and re-open this session.
    fn reopen_session(&mut self) -> bool;

    /// Calls `C_CreateObject`. PKCS #11 v2.20 section 11.7 page 128.
    fn create_object(&mut self, template: &mut [CkAttribute], object: &mut CkObjectHandle) -> CkRv;

    /// Calls `C_GenerateKeyPair`. PKCS #11 v2.20 section 11.14 page 176.
    fn generate_key_pair(
        &mut self,
        mechanism: &mut CkMechanism,
        public_key_template: &mut [CkAttribute],
        private_key_template: &mut [CkAttribute],
        public_key: &mut CkObjectHandle,
        private_key: &mut CkObjectHandle,
    ) -> CkRv;

    /// Calls `C_GetAttributeValue`. PKCS #11 v2.20 section 11.7 page 133.
    fn get_attribute_value(&mut self, object: CkObjectHandle, template: &mut [CkAttribute])
        -> CkRv;

    /// Calls `C_SetAttributeValue`. PKCS #11 v2.20 section 11.7 page 135.
    fn set_attribute_value(&mut self, object: CkObjectHandle, template: &mut [CkAttribute])
        -> CkRv;
}

/// `ChapsSlotSessionFactory`.
pub trait ChapsSlotSessionFactory {
    /// Returns a session for the slot `slot_id`. If loading the library,
    /// resolving its symbols or opening the session fails, returns None.
    fn create_chaps_slot_session(&self, slot_id: CkSlotId) -> Option<Box<dyn ChapsSlotSession>>;
}

/// `C_OpenSession`.
pub type OpenSessionFn = Rc<dyn Fn(CkSlotId, CkFlags, &mut CkSessionHandle) -> CkRv>;
/// `C_CloseSession`.
pub type CloseSessionFn = Rc<dyn Fn(CkSessionHandle) -> CkRv>;
/// `C_CreateObject`.
pub type CreateObjectFn =
    Rc<dyn Fn(CkSessionHandle, &mut [CkAttribute], &mut CkObjectHandle) -> CkRv>;
/// `C_GenerateKeyPair`.
pub type GenerateKeyPairFn = Rc<
    dyn Fn(
        CkSessionHandle,
        &mut CkMechanism,
        &mut [CkAttribute],
        &mut [CkAttribute],
        &mut CkObjectHandle,
        &mut CkObjectHandle,
    ) -> CkRv,
>;
/// `C_GetAttributeValue`.
pub type GetAttributeValueFn =
    Rc<dyn Fn(CkSessionHandle, CkObjectHandle, &mut [CkAttribute]) -> CkRv>;
/// `C_SetAttributeValue`.
pub type SetAttributeValueFn =
    Rc<dyn Fn(CkSessionHandle, CkObjectHandle, &mut [CkAttribute]) -> CkRv>;

/// `CK_FUNCTION_LIST`, as far as this file uses it. A missing function is None,
/// which is a null pointer in C.
#[derive(Clone, Default)]
pub struct ChapsFunctionList {
    pub open_session: Option<OpenSessionFn>,
    pub close_session: Option<CloseSessionFn>,
    pub create_object: Option<CreateObjectFn>,
    pub generate_key_pair: Option<GenerateKeyPairFn>,
    pub get_attribute_value: Option<GetAttributeValueFn>,
    pub set_attribute_value: Option<SetAttributeValueFn>,
}

/// `ChapsFunctions`: the six functions that a session needs.
#[derive(Clone)]
pub struct ChapsFunctions {
    pub open_session: OpenSessionFn,
    pub close_session: CloseSessionFn,
    pub create_object: CreateObjectFn,
    pub generate_key_pair: GenerateKeyPairFn,
    pub get_attribute_value: GetAttributeValueFn,
    pub set_attribute_value: SetAttributeValueFn,
}

impl ChapsFunctions {
    /// `ChapsFunctions::GetFunctions`. Returns None unless all six functions
    /// are present.
    pub fn get_functions(function_list: &ChapsFunctionList) -> Option<ChapsFunctions> {
        Some(ChapsFunctions {
            open_session: function_list.open_session.clone()?,
            close_session: function_list.close_session.clone()?,
            create_object: function_list.create_object.clone()?,
            generate_key_pair: function_list.generate_key_pair.clone()?,
            get_attribute_value: function_list.get_attribute_value.clone()?,
            set_attribute_value: function_list.set_attribute_value.clone()?,
        })
    }
}

/// A loaded library. Dropping it does what `dlclose` does in C++.
pub trait ChapsLibraryHandle {
    /// The function list that `C_GetFunctionList` gave.
    fn function_list(&self) -> &ChapsFunctionList;
}

/// Why the library could not be used. Each is logged by the session code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    DlopenFailed = 0,
    FunctionListNotFound = 1,
    FunctionListFailed = 2,
    RequiredFunctionMissing = 3,
    OpenSessionFailed = 4,
    CloseSessionFailed = 5,
}

/// The result of loading the library. `FunctionListFailed` carries the
/// `CK_RV` of `C_GetFunctionList`.
pub enum ChapsLoadError {
    DlopenFailed,
    FunctionListNotFound,
    FunctionListFailed(CkRv),
}

/// `dlopen` of `libchaps.so`, `dlsym` of `C_GetFunctionList` and the call of
/// it. Supplied by the caller.
pub trait ChapsLibrary {
    fn load(&self) -> Result<Box<dyn ChapsLibraryHandle>, ChapsLoadError>;
}

/// `kChapsPath`.
pub const CHAPS_PATH: &str = "libchaps.so";

/// `kOpenSessionFlags`. CKF_RW_SESSION is set in case the intention is to
/// generate keys. CKF_SERIAL_SESSION is always set, and Chaps checks that.
pub const OPEN_SESSION_FLAGS: CkFlags = CKF_RW_SESSION | CKF_SERIAL_SESSION;

/// `LogError(ErrorCode)`.
fn log_error(error_code: ErrorCode) {
    let mut message = ScopedLogMessage::new(file!(), line!() as i32, LogSeverity::Error);
    let _ = write!(
        message.stream(),
        "ChapsSlotSession error={}",
        error_code as i32
    );
}

/// `LogError(ErrorCode, CK_RV)`.
fn log_error_with_pkcs11(error_code: ErrorCode, pkcs11_error: CkRv) {
    let mut message = ScopedLogMessage::new(file!(), line!() as i32, LogSeverity::Error);
    let _ = write!(
        message.stream(),
        "ChapsSlotSession error={}, pkcs11_error={}",
        error_code as i32,
        pkcs11_error
    );
}

/// `ChapsSlotSessionImpl`.
pub struct ChapsSlotSessionImpl {
    /// `chaps_handle_`. Dropped last, which unloads the library.
    _chaps_handle: Option<Box<dyn ChapsLibraryHandle>>,
    functions: ChapsFunctions,
    slot_id: CkSlotId,
    session_handle: CkSessionHandle,
}

impl ChapsSlotSessionImpl {
    /// `Create`: loads the library, opens a session on `slot_id`. Returns None
    /// after logging the error if that fails.
    pub fn create(
        library: &dyn ChapsLibrary,
        slot_id: CkSlotId,
    ) -> Option<Box<ChapsSlotSessionImpl>> {
        let chaps_handle = match library.load() {
            Ok(handle) => handle,
            Err(ChapsLoadError::DlopenFailed) => {
                log_error(ErrorCode::DlopenFailed);
                return None;
            }
            Err(ChapsLoadError::FunctionListNotFound) => {
                log_error(ErrorCode::FunctionListNotFound);
                return None;
            }
            Err(ChapsLoadError::FunctionListFailed(rv)) => {
                log_error_with_pkcs11(ErrorCode::FunctionListFailed, rv);
                return None;
            }
        };

        let Some(functions) = ChapsFunctions::get_functions(chaps_handle.function_list()) else {
            log_error(ErrorCode::RequiredFunctionMissing);
            return None;
        };

        // Start a new PKCS#11 session for `slot_id`.
        let mut session_handle = CK_INVALID_HANDLE;
        let open_session_result =
            (functions.open_session)(slot_id, OPEN_SESSION_FLAGS, &mut session_handle);
        if CKR_OK != open_session_result {
            log_error_with_pkcs11(ErrorCode::OpenSessionFailed, open_session_result);
            return None;
        }

        Some(Box::new(ChapsSlotSessionImpl {
            _chaps_handle: Some(chaps_handle),
            functions,
            slot_id,
            session_handle,
        }))
    }
}

impl Drop for ChapsSlotSessionImpl {
    fn drop(&mut self) {
        if self.session_handle != CK_INVALID_HANDLE {
            let close_session_result = (self.functions.close_session)(self.session_handle);
            if close_session_result != CKR_OK {
                log_error_with_pkcs11(ErrorCode::CloseSessionFailed, close_session_result);
            }
        }
        // `chaps_handle` is dropped after this, which is the `dlclose`.
    }
}

impl ChapsSlotSession for ChapsSlotSessionImpl {
    fn reopen_session(&mut self) -> bool {
        let close_session_result = (self.functions.close_session)(self.session_handle);
        if close_session_result != CKR_SESSION_HANDLE_INVALID && close_session_result != CKR_OK {
            log_error_with_pkcs11(ErrorCode::CloseSessionFailed, close_session_result);
        }
        self.session_handle = CK_INVALID_HANDLE;

        let open_session_result = (self.functions.open_session)(
            self.slot_id,
            OPEN_SESSION_FLAGS,
            &mut self.session_handle,
        );
        if CKR_OK != open_session_result {
            log_error_with_pkcs11(ErrorCode::OpenSessionFailed, open_session_result);
            return false;
        }
        true
    }

    fn create_object(&mut self, template: &mut [CkAttribute], object: &mut CkObjectHandle) -> CkRv {
        (self.functions.create_object)(self.session_handle, template, object)
    }

    fn generate_key_pair(
        &mut self,
        mechanism: &mut CkMechanism,
        public_key_template: &mut [CkAttribute],
        private_key_template: &mut [CkAttribute],
        public_key: &mut CkObjectHandle,
        private_key: &mut CkObjectHandle,
    ) -> CkRv {
        (self.functions.generate_key_pair)(
            self.session_handle,
            mechanism,
            public_key_template,
            private_key_template,
            public_key,
            private_key,
        )
    }

    fn get_attribute_value(
        &mut self,
        object: CkObjectHandle,
        template: &mut [CkAttribute],
    ) -> CkRv {
        (self.functions.get_attribute_value)(self.session_handle, object, template)
    }

    fn set_attribute_value(
        &mut self,
        object: CkObjectHandle,
        template: &mut [CkAttribute],
    ) -> CkRv {
        (self.functions.set_attribute_value)(self.session_handle, object, template)
    }
}

/// `ChapsSlotSessionFactoryImpl`: creates the sessions with the library that
/// the caller supplies.
pub struct ChapsSlotSessionFactoryImpl {
    library: Rc<dyn ChapsLibrary>,
}

impl ChapsSlotSessionFactoryImpl {
    /// The factory uses `library` for every session it creates.
    pub fn new(library: Rc<dyn ChapsLibrary>) -> Self {
        Self { library }
    }
}

impl ChapsSlotSessionFactory for ChapsSlotSessionFactoryImpl {
    fn create_chaps_slot_session(&self, slot_id: CkSlotId) -> Option<Box<dyn ChapsSlotSession>> {
        ChapsSlotSessionImpl::create(self.library.as_ref(), slot_id)
            .map(|session| session as Box<dyn ChapsSlotSession>)
    }
}
