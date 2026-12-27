// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/chaps/session_chaps_client.h` and
//! `session_chaps_client.cc`.
//!
//! The class opens the PKCS #11 sessions that most requests to chaps need. It
//! opens a new session for a slot when there is none at the start of a method.
//! `attempts_left` is how many times the method may try to open one. When that
//! fails, the callback gets `CKR_FAILED_TO_OPEN_SESSION`.
//!
//! The C++ `ash::ChapsClient::Get()` global is replaced by a client that the
//! caller passes in. `None` plays the part of a null global, and then every method
//! fails with `CKR_DBUS_CLIENT_IS_NULL`.
//!
//! The C++ `base::WeakPtr` is replaced by `Weak`. A reply that arrives after the
//! client is dropped does not run the callback, as with the C++ weak pointers.
//! The C++ sequence checker is replaced by `Rc`, which is not `Send`, so the client
//! runs on one thread only.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::chaps_client::ChapsClient;
use crate::chaps_proto::{AttributeList, CKR_DBUS_CLIENT_IS_NULL, CKR_FAILED_TO_OPEN_SESSION};
use crate::pkcs11_definitions::{
    CKF_RW_SESSION, CKF_SERIAL_SESSION, CKR_OK, CKR_SESSION_CLOSED, CKR_SESSION_HANDLE_INVALID,
    INVALID_SESSION_ID,
};

/// The most object handles that `FindObjects` returns: 2^20, which is 8 MiB of
/// handles.
pub const FIND_OBJECTS_MAX_COUNT: u64 = 1 << 20;

/// The flags for `OpenSession`. `CKF_SERIAL_SESSION` is always set, as chaps
/// checks for it.
const SESSION_FLAGS: u64 = CKF_RW_SESSION | CKF_SERIAL_SESSION;

/// The largest signature that is read: an RSA-4096 signature is 512 bytes, and an
/// EC P-256 signature is 64 bytes.
const SIGN_MAX_OUT_LENGTH: u64 = 512;

/// `SessionChapsClient::SlotId`, a `base::StrongAlias<uint64_t>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SlotId(u64);

impl SlotId {
    /// Wraps a slot id.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// The wrapped value.
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// `SessionChapsClient::SessionId`, a `base::StrongAlias<uint64_t>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId(u64);

impl SessionId {
    /// Wraps a session id.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// The wrapped value.
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// `SessionChapsClient::ObjectHandle`, a `base::StrongAlias<uint64_t>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectHandle(u64);

impl ObjectHandle {
    /// Wraps an object handle.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// The wrapped value.
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// A PKCS #11 mechanism: its type, and the parameter, which is a serialized
/// value. The C++ passes the two arguments together in every call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mechanism {
    /// The mechanism type, `CK_MECHANISM_TYPE`.
    pub mechanism_type: u64,
    /// The mechanism parameter.
    pub parameter: Vec<u8>,
}

/// `SessionChapsClient::GetMechanismListCallback`.
pub type GetMechanismListCallback = Box<dyn FnOnce(Vec<u64>, u32)>;
/// `SessionChapsClient::CreateObjectCallback`.
pub type CreateObjectCallback = Box<dyn FnOnce(ObjectHandle, u32)>;
/// `SessionChapsClient::DestroyObjectCallback`.
pub type DestroyObjectCallback = Box<dyn FnOnce(u32)>;
/// `SessionChapsClient::GetAttributeValueCallback`. The attributes are serialized.
pub type SessionGetAttributeValueCallback = Box<dyn FnOnce(Vec<u8>, u32)>;
/// `SessionChapsClient::SetAttributeValueCallback`.
pub type SetAttributeValueCallback = Box<dyn FnOnce(u32)>;
/// `SessionChapsClient::FindObjectsCallback`.
pub type FindObjectsCallback = Box<dyn FnOnce(Vec<ObjectHandle>, u32)>;
/// `SessionChapsClient::SignCallback`.
pub type SignCallback = Box<dyn FnOnce(Vec<u8>, u32)>;
/// `SessionChapsClient::GenerateKeyPairCallback`.
pub type SessionGenerateKeyPairCallback = Box<dyn FnOnce(ObjectHandle, ObjectHandle, u32)>;

/// Returns true if `result_code` says that the PKCS #11 session cannot be used
/// any more. The caller then discards its object handles and tries again.
///
/// `SessionChapsClient::IsSessionError`.
pub fn is_session_error(result_code: u32) -> bool {
    result_code == CKR_SESSION_HANDLE_INVALID || result_code == CKR_SESSION_CLOSED
}

/// `SessionChapsClient::SerializeToBytes`: the wire encoding of the list.
pub fn serialize_to_bytes(attr_list: &AttributeList) -> Vec<u8> {
    attr_list.serialize()
}

/// `SessionChapsClient`: the methods that work in a PKCS #11 session.
pub trait SessionChapsClient {
    /// PKCS #11 v2.20 section 11.5 page 111.
    fn get_mechanism_list(&self, slot_id: SlotId, callback: GetMechanismListCallback);

    /// PKCS #11 v2.20 section 11.7 page 128. `attributes` is a serialized list.
    fn create_object(
        &self,
        slot_id: SlotId,
        attributes: &[u8],
        attempts_left: i32,
        callback: CreateObjectCallback,
    );

    /// PKCS #11 v2.20 section 11.7 page 131.
    fn destroy_object(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attempts_left: i32,
        callback: DestroyObjectCallback,
    );

    /// PKCS #11 v2.20 section 11.7 page 133. `attributes_query` is a serialized
    /// list.
    fn get_attribute_value(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attributes_query: Vec<u8>,
        attempts_left: i32,
        callback: SessionGetAttributeValueCallback,
    );

    /// PKCS #11 v2.20 section 11.7 page 135. `attributes` is a serialized list.
    fn set_attribute_value(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attributes: Vec<u8>,
        attempts_left: i32,
        callback: SetAttributeValueCallback,
    );

    /// Combines the FindObjects methods, PKCS #11 v2.20 section 11.7 pages
    /// 136-138. Returns up to `FIND_OBJECTS_MAX_COUNT` handles.
    fn find_objects(
        &self,
        slot_id: SlotId,
        attributes: Vec<u8>,
        attempts_left: i32,
        callback: FindObjectsCallback,
    );

    /// Combines SignInit and Sign, PKCS #11 v2.20 section 11.7 pages 152-153.
    fn sign(
        &self,
        slot_id: SlotId,
        mechanism: Mechanism,
        key_handle: ObjectHandle,
        data: Vec<u8>,
        attempts_left: i32,
        callback: SignCallback,
    );

    /// PKCS #11 v2.20 section 11.14 page 176. The attributes are serialized lists.
    fn generate_key_pair(
        &self,
        slot_id: SlotId,
        mechanism: Mechanism,
        public_key_attributes: Vec<u8>,
        private_key_attributes: Vec<u8>,
        attempts_left: i32,
        callback: SessionGenerateKeyPairCallback,
    );
}

/// The state that the callbacks of a `SessionChapsClientImpl` keep a weak
/// reference to.
struct State<C> {
    chaps: Option<Rc<C>>,
    sessions_map: RefCell<BTreeMap<SlotId, SessionId>>,
}

/// `SessionChapsClientImpl`: the implementation of `SessionChapsClient` that
/// talks to chaps through a `ChapsClient`.
pub struct SessionChapsClientImpl<C: ChapsClient + 'static> {
    state: Rc<State<C>>,
}

impl<C: ChapsClient + 'static> SessionChapsClientImpl<C> {
    /// Creates the client. `chaps` is the D-Bus client, or `None` for a null
    /// client.
    pub fn new(chaps: Option<Rc<C>>) -> Self {
        Self {
            state: Rc::new(State {
                chaps,
                sessions_map: RefCell::new(BTreeMap::new()),
            }),
        }
    }

    /// Opens a session for `slot_id`, saves it and then runs `retry`, whatever the
    /// result of the open was.
    ///
    /// C++: `OpenSession` with `SaveSessionId` bound to a weak pointer. If the
    /// weak pointer is gone, `retry` is dropped without running.
    fn open_session_then(
        state: &Rc<State<C>>,
        chaps: &C,
        slot_id: SlotId,
        retry: Box<dyn FnOnce()>,
    ) {
        let weak = Rc::downgrade(state);
        chaps.open_session(
            slot_id.value(),
            SESSION_FLAGS,
            Box::new(move |session_id, result_code| {
                if let Some(state) = weak.upgrade() {
                    state.save_session_id(slot_id, session_id, result_code);
                    retry();
                }
            }),
        );
    }

    fn create_object_in(
        state: &Rc<State<C>>,
        slot_id: SlotId,
        attributes: &[u8],
        attempts_left: i32,
        callback: CreateObjectCallback,
    ) {
        let Some(chaps) = state.chaps.clone() else {
            return callback(ObjectHandle::new(0), CKR_DBUS_CLIENT_IS_NULL);
        };
        let session_id = state.get_session_for_slot(slot_id);
        if session_id.value() == INVALID_SESSION_ID {
            if attempts_left <= 0 {
                return callback(ObjectHandle::new(0), CKR_FAILED_TO_OPEN_SESSION);
            }
            let attempts_left = attempts_left - 1;
            let weak = Rc::downgrade(state);
            let attributes = attributes.to_vec();
            let retry: Box<dyn FnOnce()> = Box::new(move || {
                if let Some(state) = weak.upgrade() {
                    Self::create_object_in(&state, slot_id, &attributes, attempts_left, callback);
                }
            });
            return Self::open_session_then(state, &chaps, slot_id, retry);
        }
        let weak = Rc::downgrade(state);
        chaps.create_object(
            session_id.value(),
            attributes,
            Box::new(move |object_handle, result_code| {
                if let Some(state) = weak.upgrade() {
                    state.did_create_object(slot_id, callback, object_handle, result_code);
                }
            }),
        );
    }

    fn destroy_object_in(
        state: &Rc<State<C>>,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attempts_left: i32,
        callback: DestroyObjectCallback,
    ) {
        let Some(chaps) = state.chaps.clone() else {
            return callback(CKR_DBUS_CLIENT_IS_NULL);
        };
        let session_id = state.get_session_for_slot(slot_id);
        if session_id.value() == INVALID_SESSION_ID {
            if attempts_left <= 0 {
                return callback(CKR_FAILED_TO_OPEN_SESSION);
            }
            let attempts_left = attempts_left - 1;
            let weak = Rc::downgrade(state);
            let retry: Box<dyn FnOnce()> = Box::new(move || {
                if let Some(state) = weak.upgrade() {
                    Self::destroy_object_in(
                        &state,
                        slot_id,
                        object_handle,
                        attempts_left,
                        callback,
                    );
                }
            });
            return Self::open_session_then(state, &chaps, slot_id, retry);
        }
        let weak = Rc::downgrade(state);
        chaps.destroy_object(
            session_id.value(),
            object_handle.value(),
            Box::new(move |result_code| {
                if let Some(state) = weak.upgrade() {
                    state.did_destroy_object(slot_id, callback, result_code);
                }
            }),
        );
    }

    fn get_attribute_value_in(
        state: &Rc<State<C>>,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attributes_query: Vec<u8>,
        attempts_left: i32,
        callback: SessionGetAttributeValueCallback,
    ) {
        let Some(chaps) = state.chaps.clone() else {
            return callback(Vec::new(), CKR_DBUS_CLIENT_IS_NULL);
        };
        let session_id = state.get_session_for_slot(slot_id);
        if session_id.value() == INVALID_SESSION_ID {
            if attempts_left <= 0 {
                return callback(Vec::new(), CKR_FAILED_TO_OPEN_SESSION);
            }
            let attempts_left = attempts_left - 1;
            let weak = Rc::downgrade(state);
            let retry: Box<dyn FnOnce()> = Box::new(move || {
                if let Some(state) = weak.upgrade() {
                    Self::get_attribute_value_in(
                        &state,
                        slot_id,
                        object_handle,
                        attributes_query,
                        attempts_left,
                        callback,
                    );
                }
            });
            return Self::open_session_then(state, &chaps, slot_id, retry);
        }
        let weak = Rc::downgrade(state);
        chaps.get_attribute_value(
            session_id.value(),
            object_handle.value(),
            &attributes_query,
            Box::new(move |attributes, result_code| {
                if let Some(state) = weak.upgrade() {
                    state.did_get_attribute_value(slot_id, callback, attributes, result_code);
                }
            }),
        );
    }

    fn set_attribute_value_in(
        state: &Rc<State<C>>,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attributes: Vec<u8>,
        attempts_left: i32,
        callback: SetAttributeValueCallback,
    ) {
        let Some(chaps) = state.chaps.clone() else {
            return callback(CKR_DBUS_CLIENT_IS_NULL);
        };
        let session_id = state.get_session_for_slot(slot_id);
        if session_id.value() == INVALID_SESSION_ID {
            if attempts_left <= 0 {
                return callback(CKR_FAILED_TO_OPEN_SESSION);
            }
            let attempts_left = attempts_left - 1;
            let weak = Rc::downgrade(state);
            let retry: Box<dyn FnOnce()> = Box::new(move || {
                if let Some(state) = weak.upgrade() {
                    Self::set_attribute_value_in(
                        &state,
                        slot_id,
                        object_handle,
                        attributes,
                        attempts_left,
                        callback,
                    );
                }
            });
            return Self::open_session_then(state, &chaps, slot_id, retry);
        }
        let weak = Rc::downgrade(state);
        chaps.set_attribute_value(
            session_id.value(),
            object_handle.value(),
            &attributes,
            Box::new(move |result_code| {
                if let Some(state) = weak.upgrade() {
                    state.did_set_attribute_value(slot_id, callback, result_code);
                }
            }),
        );
    }

    fn find_objects_in(
        state: &Rc<State<C>>,
        slot_id: SlotId,
        attributes: Vec<u8>,
        attempts_left: i32,
        callback: FindObjectsCallback,
    ) {
        let Some(chaps) = state.chaps.clone() else {
            return callback(Vec::new(), CKR_DBUS_CLIENT_IS_NULL);
        };
        let session_id = state.get_session_for_slot(slot_id);
        if session_id.value() == INVALID_SESSION_ID {
            if attempts_left <= 0 {
                return callback(Vec::new(), CKR_FAILED_TO_OPEN_SESSION);
            }
            let attempts_left = attempts_left - 1;
            let weak = Rc::downgrade(state);
            let retry: Box<dyn FnOnce()> = Box::new(move || {
                if let Some(state) = weak.upgrade() {
                    Self::find_objects_in(&state, slot_id, attributes, attempts_left, callback);
                }
            });
            return Self::open_session_then(state, &chaps, slot_id, retry);
        }
        let weak = Rc::downgrade(state);
        chaps.find_objects_init(
            session_id.value(),
            &attributes,
            Box::new(move |result_code| {
                if let Some(state) = weak.upgrade() {
                    State::did_find_objects_init(&state, slot_id, callback, result_code);
                }
            }),
        );
    }

    fn sign_in(
        state: &Rc<State<C>>,
        slot_id: SlotId,
        mechanism: Mechanism,
        key_handle: ObjectHandle,
        data: Vec<u8>,
        attempts_left: i32,
        callback: SignCallback,
    ) {
        let Some(chaps) = state.chaps.clone() else {
            return callback(Vec::new(), CKR_DBUS_CLIENT_IS_NULL);
        };
        let session_id = state.get_session_for_slot(slot_id);
        if session_id.value() == INVALID_SESSION_ID {
            if attempts_left <= 0 {
                return callback(Vec::new(), CKR_FAILED_TO_OPEN_SESSION);
            }
            let attempts_left = attempts_left - 1;
            let weak = Rc::downgrade(state);
            let retry: Box<dyn FnOnce()> = Box::new(move || {
                if let Some(state) = weak.upgrade() {
                    Self::sign_in(
                        &state,
                        slot_id,
                        mechanism,
                        key_handle,
                        data,
                        attempts_left,
                        callback,
                    );
                }
            });
            return Self::open_session_then(state, &chaps, slot_id, retry);
        }
        let weak = Rc::downgrade(state);
        chaps.sign_init(
            session_id.value(),
            mechanism.mechanism_type,
            &mechanism.parameter,
            key_handle.value(),
            Box::new(move |result_code| {
                if let Some(state) = weak.upgrade() {
                    State::did_sign_init(&state, slot_id, data, callback, result_code);
                }
            }),
        );
    }

    fn generate_key_pair_in(
        state: &Rc<State<C>>,
        slot_id: SlotId,
        mechanism: Mechanism,
        public_attributes: Vec<u8>,
        private_attributes: Vec<u8>,
        attempts_left: i32,
        callback: SessionGenerateKeyPairCallback,
    ) {
        let Some(chaps) = state.chaps.clone() else {
            return callback(
                ObjectHandle::new(0),
                ObjectHandle::new(0),
                CKR_DBUS_CLIENT_IS_NULL,
            );
        };
        let session_id = state.get_session_for_slot(slot_id);
        if session_id.value() == INVALID_SESSION_ID {
            if attempts_left <= 0 {
                return callback(
                    ObjectHandle::new(0),
                    ObjectHandle::new(0),
                    CKR_FAILED_TO_OPEN_SESSION,
                );
            }
            let attempts_left = attempts_left - 1;
            let weak = Rc::downgrade(state);
            let retry: Box<dyn FnOnce()> = Box::new(move || {
                if let Some(state) = weak.upgrade() {
                    Self::generate_key_pair_in(
                        &state,
                        slot_id,
                        mechanism,
                        public_attributes,
                        private_attributes,
                        attempts_left,
                        callback,
                    );
                }
            });
            return Self::open_session_then(state, &chaps, slot_id, retry);
        }
        let weak = Rc::downgrade(state);
        chaps.generate_key_pair(
            session_id.value(),
            mechanism.mechanism_type,
            &mechanism.parameter,
            &public_attributes,
            &private_attributes,
            Box::new(move |public_key_handle, private_key_handle, result_code| {
                if let Some(state) = weak.upgrade() {
                    state.did_generate_key_pair(
                        slot_id,
                        callback,
                        public_key_handle,
                        private_key_handle,
                        result_code,
                    );
                }
            }),
        );
    }
}

impl<C: ChapsClient + 'static> State<C> {
    /// `GetSessionForSlot`. Returns the invalid session id if there is none.
    fn get_session_for_slot(&self, slot_id: SlotId) -> SessionId {
        self.sessions_map
            .borrow()
            .get(&slot_id)
            .copied()
            .unwrap_or(SessionId::new(INVALID_SESSION_ID))
    }

    /// `SaveSessionId`, without the running of the callback. A failure is not
    /// stored; the C++ logs it, which this crate does not do.
    fn save_session_id(&self, slot_id: SlotId, session_id: u64, result_code: u32) {
        if result_code == CKR_OK {
            self.sessions_map
                .borrow_mut()
                .insert(slot_id, SessionId::new(session_id));
        }
    }

    /// Forgets the session of `slot_id` if `result_code` says it cannot be used.
    fn forget_session_on_error(&self, slot_id: SlotId, result_code: u32) {
        if is_session_error(result_code) {
            self.sessions_map.borrow_mut().remove(&slot_id);
        }
    }

    fn did_create_object(
        &self,
        slot_id: SlotId,
        callback: CreateObjectCallback,
        object_handle: u64,
        result_code: u32,
    ) {
        self.forget_session_on_error(slot_id, result_code);
        callback(ObjectHandle::new(object_handle), result_code);
    }

    fn did_destroy_object(
        &self,
        slot_id: SlotId,
        callback: DestroyObjectCallback,
        result_code: u32,
    ) {
        self.forget_session_on_error(slot_id, result_code);
        callback(result_code);
    }

    fn did_get_attribute_value(
        &self,
        slot_id: SlotId,
        callback: SessionGetAttributeValueCallback,
        attributes: Vec<u8>,
        result_code: u32,
    ) {
        self.forget_session_on_error(slot_id, result_code);
        callback(attributes, result_code);
    }

    fn did_set_attribute_value(
        &self,
        slot_id: SlotId,
        callback: SetAttributeValueCallback,
        result_code: u32,
    ) {
        self.forget_session_on_error(slot_id, result_code);
        callback(result_code);
    }

    /// `DidFindObjectsInit`. Continues with `FindObjects`, so it needs the weak
    /// reference to the state.
    ///
    /// # Panics
    ///
    /// Panics if no session exists after the init succeeded. The C++ CHECKs this.
    fn did_find_objects_init(
        state: &Rc<Self>,
        slot_id: SlotId,
        callback: FindObjectsCallback,
        result_code: u32,
    ) {
        if is_session_error(result_code) {
            state.sessions_map.borrow_mut().remove(&slot_id);
            return callback(Vec::new(), result_code);
        }
        if result_code != CKR_OK {
            return callback(Vec::new(), result_code);
        }
        let session_id = state.get_session_for_slot(slot_id);
        assert_ne!(
            session_id.value(),
            INVALID_SESSION_ID,
            "a session must exist after FindObjectsInit succeeded"
        );
        let Some(chaps) = state.chaps.clone() else {
            return callback(Vec::new(), CKR_DBUS_CLIENT_IS_NULL);
        };
        let weak = Rc::downgrade(state);
        chaps.find_objects(
            session_id.value(),
            FIND_OBJECTS_MAX_COUNT,
            Box::new(move |object_list, result_code| {
                if let Some(state) = weak.upgrade() {
                    Self::did_find_objects(&state, slot_id, callback, object_list, result_code);
                }
            }),
        );
    }

    /// `DidFindObjects`. Continues with `FindObjectsFinal`.
    ///
    /// # Panics
    ///
    /// Panics if no session exists after the search succeeded. The C++ CHECKs this.
    fn did_find_objects(
        state: &Rc<Self>,
        slot_id: SlotId,
        callback: FindObjectsCallback,
        object_list: Vec<u64>,
        result_code: u32,
    ) {
        if is_session_error(result_code) {
            state.sessions_map.borrow_mut().remove(&slot_id);
            return callback(Vec::new(), result_code);
        }
        if result_code != CKR_OK {
            return callback(Vec::new(), result_code);
        }
        let session_id = state.get_session_for_slot(slot_id);
        assert_ne!(
            session_id.value(),
            INVALID_SESSION_ID,
            "a session must exist after FindObjects succeeded"
        );
        let typed_list: Vec<ObjectHandle> =
            object_list.into_iter().map(ObjectHandle::new).collect();
        let Some(chaps) = state.chaps.clone() else {
            return callback(Vec::new(), CKR_DBUS_CLIENT_IS_NULL);
        };
        let weak = Rc::downgrade(state);
        chaps.find_objects_final(
            session_id.value(),
            Box::new(move |result_code| {
                if let Some(state) = weak.upgrade() {
                    state.did_find_objects_final(slot_id, callback, typed_list, result_code);
                }
            }),
        );
    }

    /// `DidFindObjectsFinal`. A failure to finish the search is not reported: the
    /// objects were found, so the callback gets `CKR_OK`. The C++ logs the failure.
    fn did_find_objects_final(
        &self,
        slot_id: SlotId,
        callback: FindObjectsCallback,
        object_list: Vec<ObjectHandle>,
        result_code: u32,
    ) {
        self.forget_session_on_error(slot_id, result_code);
        callback(object_list, CKR_OK);
    }

    /// `DidSignInit`. Continues with `Sign`, so it needs the weak reference to the
    /// state.
    ///
    /// # Panics
    ///
    /// Panics if no session exists after `SignInit` succeeded. The C++ CHECKs this.
    fn did_sign_init(
        state: &Rc<Self>,
        slot_id: SlotId,
        data: Vec<u8>,
        callback: SignCallback,
        result_code: u32,
    ) {
        if is_session_error(result_code) {
            state.sessions_map.borrow_mut().remove(&slot_id);
            return callback(Vec::new(), result_code);
        }
        if result_code != CKR_OK {
            return callback(Vec::new(), result_code);
        }
        let session_id = state.get_session_for_slot(slot_id);
        assert_ne!(
            session_id.value(),
            INVALID_SESSION_ID,
            "a session must exist after SignInit succeeded"
        );
        let Some(chaps) = state.chaps.clone() else {
            return callback(Vec::new(), CKR_DBUS_CLIENT_IS_NULL);
        };
        let weak = Rc::downgrade(state);
        chaps.sign(
            session_id.value(),
            &data,
            SIGN_MAX_OUT_LENGTH,
            Box::new(move |actual_out_length, signature, result_code| {
                let _ = actual_out_length;
                if let Some(state) = weak.upgrade() {
                    state.did_sign(slot_id, callback, signature, result_code);
                }
            }),
        );
    }

    fn did_sign(
        &self,
        slot_id: SlotId,
        callback: SignCallback,
        signature: Vec<u8>,
        result_code: u32,
    ) {
        self.forget_session_on_error(slot_id, result_code);
        callback(signature, result_code);
    }

    fn did_generate_key_pair(
        &self,
        slot_id: SlotId,
        callback: SessionGenerateKeyPairCallback,
        public_key_handle: u64,
        private_key_handle: u64,
        result_code: u32,
    ) {
        self.forget_session_on_error(slot_id, result_code);
        callback(
            ObjectHandle::new(public_key_handle),
            ObjectHandle::new(private_key_handle),
            result_code,
        );
    }
}

impl<C: ChapsClient + 'static> SessionChapsClient for SessionChapsClientImpl<C> {
    fn get_mechanism_list(&self, slot_id: SlotId, callback: GetMechanismListCallback) {
        let Some(chaps) = self.state.chaps.clone() else {
            return callback(Vec::new(), CKR_DBUS_CLIENT_IS_NULL);
        };
        chaps.get_mechanism_list(slot_id.value(), callback);
    }

    fn create_object(
        &self,
        slot_id: SlotId,
        attributes: &[u8],
        attempts_left: i32,
        callback: CreateObjectCallback,
    ) {
        Self::create_object_in(&self.state, slot_id, attributes, attempts_left, callback);
    }

    fn destroy_object(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attempts_left: i32,
        callback: DestroyObjectCallback,
    ) {
        Self::destroy_object_in(&self.state, slot_id, object_handle, attempts_left, callback);
    }

    fn get_attribute_value(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attributes_query: Vec<u8>,
        attempts_left: i32,
        callback: SessionGetAttributeValueCallback,
    ) {
        Self::get_attribute_value_in(
            &self.state,
            slot_id,
            object_handle,
            attributes_query,
            attempts_left,
            callback,
        );
    }

    fn set_attribute_value(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attributes: Vec<u8>,
        attempts_left: i32,
        callback: SetAttributeValueCallback,
    ) {
        Self::set_attribute_value_in(
            &self.state,
            slot_id,
            object_handle,
            attributes,
            attempts_left,
            callback,
        );
    }

    fn find_objects(
        &self,
        slot_id: SlotId,
        attributes: Vec<u8>,
        attempts_left: i32,
        callback: FindObjectsCallback,
    ) {
        Self::find_objects_in(&self.state, slot_id, attributes, attempts_left, callback);
    }

    fn sign(
        &self,
        slot_id: SlotId,
        mechanism: Mechanism,
        key_handle: ObjectHandle,
        data: Vec<u8>,
        attempts_left: i32,
        callback: SignCallback,
    ) {
        Self::sign_in(
            &self.state,
            slot_id,
            mechanism,
            key_handle,
            data,
            attempts_left,
            callback,
        );
    }

    fn generate_key_pair(
        &self,
        slot_id: SlotId,
        mechanism: Mechanism,
        public_key_attributes: Vec<u8>,
        private_key_attributes: Vec<u8>,
        attempts_left: i32,
        callback: SessionGenerateKeyPairCallback,
    ) {
        Self::generate_key_pair_in(
            &self.state,
            slot_id,
            mechanism,
            public_key_attributes,
            private_key_attributes,
            attempts_left,
            callback,
        );
    }
}

#[cfg(test)]
#[path = "session_chaps_client_tests.rs"]
mod tests;
