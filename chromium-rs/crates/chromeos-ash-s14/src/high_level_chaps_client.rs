// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/chaps/high_level_chaps_client.h` and
//! `high_level_chaps_client.cc`.
//!
//! The class is a layer over `SessionChapsClient`. It turns the calls on
//! `chaps::AttributeList` into serialized bytes, and it adds two things: a
//! retry for `DestroyObjectsWithRetries` and the length handshake of
//! `GetAttributeValue`. The length handshake is needed because chaps wants a
//! buffer for each attribute before it returns the value.
//!
//! The C++ `base::WeakPtr` is replaced by `Weak`, as in
//! `session_chaps_client.rs`. A reply that arrives after the client is dropped
//! does not run the callback.

use std::cell::RefCell;
use std::rc::Rc;

use crate::chaps_proto::{
    Attribute, AttributeList, CKA_BROWSER_ENTERPRISE_CLIENT_CERT_KEY,
    CKA_CHROMEOS_BUILTIN_PROVISIONING_PROFILE_ID, CKA_CHROMEOS_KEY_PERMISSIONS,
    CKR_DBUS_DECODING_ERROR, KEY_IN_SOFTWARE_ATTRIBUTE, KEY_PERMISSIONS_SIZE_HINT,
};
use crate::pkcs11_definitions::{
    CkBBool, CKA_EC_POINT, CKA_ID, CKA_KEY_TYPE, CKA_LABEL, CKA_MODULUS, CKA_PUBLIC_EXPONENT,
    CKA_VALUE, CKR_BUFFER_TOO_SMALL, CKR_OK, CK_KEY_TYPE_SIZE,
};
use crate::session_chaps_client::{
    is_session_error, serialize_to_bytes, CreateObjectCallback, DestroyObjectCallback,
    FindObjectsCallback, GetMechanismListCallback, Mechanism, ObjectHandle, SessionChapsClient,
    SessionGenerateKeyPairCallback, SetAttributeValueCallback, SignCallback, SlotId,
};

/// The number of attempts that each session call may make to open a session.
const DEFAULT_ATTEMPTS: i32 = 5;

/// The largest attribute length that is allocated from a length in a reply from
/// chaps. A length from a reply is not trusted, so this bounds the memory that a
/// reply can make the client allocate. The C++ does not bound it.
pub const MAX_ATTRIBUTE_LENGTH: u32 = 1 << 20;

/// `HighLevelChapsClient::AttributeId`: the attribute types that the callers
/// ask for.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttributeId {
    Modulus = CKA_MODULUS,
    PublicExponent = CKA_PUBLIC_EXPONENT,
    EcPoint = CKA_EC_POINT,
    Pkcs11Id = CKA_ID,
    Label = CKA_LABEL,
    KeyType = CKA_KEY_TYPE,
    Value = CKA_VALUE,
    KeyInSoftware = KEY_IN_SOFTWARE_ATTRIBUTE,
    KeyPermissions = CKA_CHROMEOS_KEY_PERMISSIONS,
    CertProvisioningId = CKA_CHROMEOS_BUILTIN_PROVISIONING_PROFILE_ID,
    BrowserEnterpriseClientCertKey = CKA_BROWSER_ENTERPRISE_CLIENT_CERT_KEY,
}

/// `HighLevelChapsClient::GetAttributeValueCallback`.
pub type GetAttributeValueCallback = Box<dyn FnOnce(AttributeList, u32)>;

/// `GetDefaultLength`: the expected size of an attribute. A larger attribute is
/// still returned, but the call takes two more D-Bus calls.
fn default_length(attribute_id: AttributeId) -> u32 {
    match attribute_id {
        // The modulus of a 2048-bit RSA key. Every other supported key is smaller.
        AttributeId::Modulus => 256,
        AttributeId::PublicExponent => 3,
        AttributeId::EcPoint => 67,
        // The size of a SHA-1 hash, a typical CKA_ID.
        AttributeId::Pkcs11Id => 20,
        // An arbitrary length: a label is a user readable string, and sometimes a
        // GUID of 38 characters.
        AttributeId::Label => 40,
        AttributeId::KeyType => CK_KEY_TYPE_SIZE as u32,
        AttributeId::Value => 800,
        AttributeId::KeyInSoftware => std::mem::size_of::<CkBBool>() as u32,
        AttributeId::KeyPermissions => KEY_PERMISSIONS_SIZE_HINT,
        AttributeId::CertProvisioningId => 40,
        // A single CK_BYTE used as a boolean tag.
        AttributeId::BrowserEnterpriseClientCertKey => std::mem::size_of::<CkBBool>() as u32,
    }
}

/// A zero-filled buffer of `length` bytes, or `None` if `length` is larger than
/// `MAX_ATTRIBUTE_LENGTH`.
fn zeroed_value(length: u32) -> Option<Vec<u8>> {
    (length <= MAX_ATTRIBUTE_LENGTH).then(|| vec![0; length as usize])
}

/// `AddAttribute`: appends an attribute with `data` as its value.
pub fn add_attribute(attr_list: &mut AttributeList, attr_type: u32, data: &[u8]) {
    let new_attr = attr_list.add_attributes();
    new_attr.set_type(attr_type);
    new_attr.set_value(data.to_vec());
    // The C++ stores the size in a uint32 field, and truncates a larger size.
    new_attr.set_length(data.len() as u32);
}

/// `MakeSpan`: the native-endian bytes of an integer. The C++ returns a span of
/// the object, and this returns a copy of its bytes.
pub fn make_span<T: NativeInteger>(value: &T) -> Vec<u8> {
    value.native_bytes()
}

/// The integer types that `make_span` accepts. This is the C++ `is_integral`.
pub trait NativeInteger {
    /// The bytes of the value in native byte order.
    fn native_bytes(&self) -> Vec<u8>;
}

macro_rules! impl_native_integer {
    ($($t:ty),*) => {
        $(
            impl NativeInteger for $t {
                fn native_bytes(&self) -> Vec<u8> {
                    self.to_ne_bytes().to_vec()
                }
            }
        )*
    };
}

impl_native_integer!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);

/// `std::is_integral_v<bool>` is true in C++, and `bool` is one byte, 0 or 1.
impl NativeInteger for bool {
    fn native_bytes(&self) -> Vec<u8> {
        vec![u8::from(*self)]
    }
}

/// `HighLevelChapsClient`: the calls that the Kcer token makes on chaps.
pub trait HighLevelChapsClient {
    /// Lists the mechanisms of a slot.
    fn get_mechanism_list(&self, slot_id: SlotId, callback: GetMechanismListCallback);

    /// Creates an object with the attributes.
    fn create_object(
        &self,
        slot_id: SlotId,
        attributes: &AttributeList,
        callback: CreateObjectCallback,
    );

    /// Destroys one object.
    fn destroy_object(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        callback: DestroyObjectCallback,
    );

    /// Destroys every object. Each failed object is tried again, up to two more
    /// times. The callback gets the last error of an object that still failed.
    fn destroy_objects_with_retries(
        &self,
        slot_id: SlotId,
        object_handles: Vec<ObjectHandle>,
        callback: DestroyObjectCallback,
    );

    /// Reads the attributes of an object with the given ids.
    fn get_attribute_value(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attribute_ids: Vec<AttributeId>,
        callback: GetAttributeValueCallback,
    );

    /// Writes the attributes of one object.
    fn set_attribute_value(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attributes: &AttributeList,
        callback: SetAttributeValueCallback,
    );

    /// Writes the attributes of several objects, one after another. The C++
    /// overloads this name with the one for one object.
    fn set_attribute_value_for_objects(
        &self,
        slot_id: SlotId,
        object_handles: Vec<ObjectHandle>,
        attributes: &AttributeList,
        callback: SetAttributeValueCallback,
    );

    /// Finds the objects that match the attributes.
    fn find_objects(
        &self,
        slot_id: SlotId,
        attributes: &AttributeList,
        callback: FindObjectsCallback,
    );

    /// Signs `data` with a key.
    fn sign(
        &self,
        slot_id: SlotId,
        mechanism_type: u64,
        mechanism_parameter: &[u8],
        key_handle: ObjectHandle,
        data: Vec<u8>,
        callback: SignCallback,
    );

    /// Generates a key pair.
    fn generate_key_pair(
        &self,
        slot_id: SlotId,
        mechanism_type: u64,
        mechanism_parameter: &[u8],
        public_key_attributes: &AttributeList,
        private_key_attributes: &AttributeList,
        callback: SessionGenerateKeyPairCallback,
    );
}

/// The state that the callbacks keep a weak reference to.
struct Inner<S> {
    session_chaps_client: RefCell<Rc<S>>,
}

/// `HighLevelChapsClientImpl`.
pub struct HighLevelChapsClientImpl<S: SessionChapsClient + 'static> {
    inner: Rc<Inner<S>>,
}

impl<S: SessionChapsClient + 'static> HighLevelChapsClientImpl<S> {
    /// Creates the client on top of `session_chaps_client`.
    pub fn new(session_chaps_client: Rc<S>) -> Self {
        Self {
            inner: Rc::new(Inner {
                session_chaps_client: RefCell::new(session_chaps_client),
            }),
        }
    }

    /// `SetSessionChapsClientForTesting`.
    pub fn set_session_chaps_client_for_testing(&self, session_chaps_client: Rc<S>) {
        *self.inner.session_chaps_client.borrow_mut() = session_chaps_client;
    }
}

/// The session client. It is cloned out of the cell, so that no borrow is held
/// while a call runs.
fn current_session<S>(inner: &Inner<S>) -> Rc<S> {
    inner.session_chaps_client.borrow().clone()
}

/// The state of one `DestroyObjectsWithRetries` run.
struct DestroyRetry {
    slot_id: SlotId,
    /// The objects that are still to be destroyed. The last one is the next.
    object_handles: Vec<ObjectHandle>,
    /// The objects that failed in this pass.
    failed_handles: Vec<ObjectHandle>,
    last_error: u32,
    retries_left: i32,
}

/// `DestroyObjectsWithRetriesImpl`.
fn destroy_objects_with_retries_impl<S: SessionChapsClient + 'static>(
    inner: &Rc<Inner<S>>,
    retry: DestroyRetry,
    callback: DestroyObjectCallback,
) {
    if let Some(next_handle) = retry.object_handles.last().copied() {
        let slot_id = retry.slot_id;
        let weak = Rc::downgrade(inner);
        let chaps_callback: DestroyObjectCallback = Box::new(move |result_code| {
            if let Some(inner) = weak.upgrade() {
                destroy_objects_with_retries_handle_one_result(
                    &inner,
                    retry,
                    callback,
                    result_code,
                );
            }
        });
        return current_session(inner).destroy_object(
            slot_id,
            next_handle,
            DEFAULT_ATTEMPTS,
            chaps_callback,
        );
    }
    if !retry.failed_handles.is_empty() && retry.retries_left > 0 {
        let next_pass = DestroyRetry {
            slot_id: retry.slot_id,
            object_handles: retry.failed_handles,
            failed_handles: Vec::new(),
            last_error: retry.last_error,
            retries_left: retry.retries_left - 1,
        };
        return destroy_objects_with_retries_impl(inner, next_pass, callback);
    }
    let final_result = if retry.failed_handles.is_empty() {
        CKR_OK
    } else {
        retry.last_error
    };
    callback(final_result);
}

/// `DestroyObjectsWithRetriesHandleOneResult`.
fn destroy_objects_with_retries_handle_one_result<S: SessionChapsClient + 'static>(
    inner: &Rc<Inner<S>>,
    mut retry: DestroyRetry,
    callback: DestroyObjectCallback,
    result_code: u32,
) {
    if is_session_error(result_code) {
        return callback(result_code);
    }
    if result_code != CKR_OK {
        if let Some(handle) = retry.object_handles.last().copied() {
            retry.failed_handles.push(handle);
        }
        retry.last_error = result_code;
    }
    retry.object_handles.pop();
    destroy_objects_with_retries_impl(inner, retry, callback);
}

/// `DidGetAttributeValue`: the first reply. A buffer that was too small starts the
/// length handshake.
fn did_get_attribute_value<S: SessionChapsClient + 'static>(
    inner: &Rc<Inner<S>>,
    slot_id: SlotId,
    object_handle: ObjectHandle,
    callback: GetAttributeValueCallback,
    attributes: Vec<u8>,
    result_code: u32,
) {
    let Some(mut decoded) = AttributeList::parse(&attributes) else {
        return callback(AttributeList::default(), CKR_DBUS_DECODING_ERROR);
    };
    if result_code != CKR_BUFFER_TOO_SMALL {
        // On success `decoded` holds the result. On an error it holds the
        // attributes that chaps found, if any.
        return callback(decoded, result_code);
    }
    // One or more buffers were too small, so chaps returned only some attributes.
    // Every attribute asks for its size again, to keep the code simple.
    for attr in decoded.attributes_mut() {
        // Clearing the value asks for the size of the stored attribute.
        attr.clear_value();
        attr.set_length(0);
    }
    let weak = Rc::downgrade(inner);
    current_session(inner).get_attribute_value(
        slot_id,
        object_handle,
        serialize_to_bytes(&decoded),
        DEFAULT_ATTEMPTS,
        Box::new(move |attributes, result_code| {
            if let Some(inner) = weak.upgrade() {
                did_get_attribute_length(
                    &inner,
                    slot_id,
                    object_handle,
                    callback,
                    attributes,
                    result_code,
                );
            }
        }),
    );
}

/// `DidGetAttributeLength`: the sizes of the attributes. Asks for the values with
/// those sizes.
fn did_get_attribute_length<S: SessionChapsClient + 'static>(
    inner: &Rc<Inner<S>>,
    slot_id: SlotId,
    object_handle: ObjectHandle,
    callback: GetAttributeValueCallback,
    attributes: Vec<u8>,
    result_code: u32,
) {
    if result_code != CKR_OK {
        return callback(AttributeList::default(), result_code);
    }
    let Some(mut decoded) = AttributeList::parse(&attributes) else {
        return callback(AttributeList::default(), CKR_DBUS_DECODING_ERROR);
    };
    for attr in decoded.attributes_mut() {
        // A reply that asks for more than the limit is refused, as it is not a
        // size that the client can allocate.
        let Some(value) = zeroed_value(attr.length()) else {
            return callback(AttributeList::default(), CKR_DBUS_DECODING_ERROR);
        };
        attr.set_value(value);
    }
    let weak = Rc::downgrade(inner);
    current_session(inner).get_attribute_value(
        slot_id,
        object_handle,
        serialize_to_bytes(&decoded),
        DEFAULT_ATTEMPTS,
        Box::new(move |attributes, result_code| {
            if weak.upgrade().is_some() {
                did_get_attribute_value_with_length(callback, attributes, result_code);
            }
        }),
    );
}

/// `DidGetAttributeValueWithLength`: the last reply.
fn did_get_attribute_value_with_length(
    callback: GetAttributeValueCallback,
    attributes: Vec<u8>,
    result_code: u32,
) {
    let Some(decoded) = AttributeList::parse(&attributes) else {
        return callback(AttributeList::default(), CKR_DBUS_DECODING_ERROR);
    };
    callback(decoded, result_code);
}

/// `SetAttributeValueImpl`: writes the attributes to the objects, from the last
/// one to the first. Keeps the last error.
fn set_attribute_value_impl<S: SessionChapsClient + 'static>(
    inner: &Rc<Inner<S>>,
    slot_id: SlotId,
    mut object_handles: Vec<ObjectHandle>,
    attributes: AttributeList,
    callback: SetAttributeValueCallback,
    mut last_error: u32,
    new_result_code: u32,
) {
    if new_result_code != CKR_OK {
        last_error = new_result_code;
    }
    let Some(next_handle) = object_handles.pop() else {
        return callback(last_error);
    };
    let weak = Rc::downgrade(inner);
    let attributes_for_next = attributes.clone();
    current_session(inner).set_attribute_value(
        slot_id,
        next_handle,
        serialize_to_bytes(&attributes_for_next),
        DEFAULT_ATTEMPTS,
        Box::new(move |result_code| {
            if let Some(inner) = weak.upgrade() {
                set_attribute_value_impl(
                    &inner,
                    slot_id,
                    object_handles,
                    attributes,
                    callback,
                    last_error,
                    result_code,
                );
            }
        }),
    );
}

impl<S: SessionChapsClient + 'static> HighLevelChapsClient for HighLevelChapsClientImpl<S> {
    fn get_mechanism_list(&self, slot_id: SlotId, callback: GetMechanismListCallback) {
        current_session(&self.inner).get_mechanism_list(slot_id, callback);
    }

    fn create_object(
        &self,
        slot_id: SlotId,
        attributes: &AttributeList,
        callback: CreateObjectCallback,
    ) {
        current_session(&self.inner).create_object(
            slot_id,
            &serialize_to_bytes(attributes),
            DEFAULT_ATTEMPTS,
            callback,
        );
    }

    fn destroy_object(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        callback: DestroyObjectCallback,
    ) {
        current_session(&self.inner).destroy_object(
            slot_id,
            object_handle,
            DEFAULT_ATTEMPTS,
            callback,
        );
    }

    fn destroy_objects_with_retries(
        &self,
        slot_id: SlotId,
        object_handles: Vec<ObjectHandle>,
        callback: DestroyObjectCallback,
    ) {
        let retry = DestroyRetry {
            slot_id,
            object_handles,
            failed_handles: Vec::new(),
            last_error: CKR_OK,
            retries_left: 2,
        };
        destroy_objects_with_retries_impl(&self.inner, retry, callback);
    }

    fn get_attribute_value(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attribute_ids: Vec<AttributeId>,
        callback: GetAttributeValueCallback,
    ) {
        let mut attributes_query = AttributeList::default();
        for attribute_id in attribute_ids {
            let length = default_length(attribute_id);
            let attr: &mut Attribute = attributes_query.add_attributes();
            attr.set_type(attribute_id as u32);
            attr.set_length(length);
            // The buffer is needed for its size. Over D-Bus the reply comes in a
            // separate message, but chaps reads the size of this buffer to
            // allocate its reply.
            attr.set_value(vec![0; length as usize]);
        }
        let weak = Rc::downgrade(&self.inner);
        current_session(&self.inner).get_attribute_value(
            slot_id,
            object_handle,
            serialize_to_bytes(&attributes_query),
            DEFAULT_ATTEMPTS,
            Box::new(move |attributes, result_code| {
                if let Some(inner) = weak.upgrade() {
                    did_get_attribute_value(
                        &inner,
                        slot_id,
                        object_handle,
                        callback,
                        attributes,
                        result_code,
                    );
                }
            }),
        );
    }

    fn set_attribute_value(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attributes: &AttributeList,
        callback: SetAttributeValueCallback,
    ) {
        current_session(&self.inner).set_attribute_value(
            slot_id,
            object_handle,
            serialize_to_bytes(attributes),
            DEFAULT_ATTEMPTS,
            callback,
        );
    }

    fn set_attribute_value_for_objects(
        &self,
        slot_id: SlotId,
        object_handles: Vec<ObjectHandle>,
        attributes: &AttributeList,
        callback: SetAttributeValueCallback,
    ) {
        set_attribute_value_impl(
            &self.inner,
            slot_id,
            object_handles,
            attributes.clone(),
            callback,
            CKR_OK,
            CKR_OK,
        );
    }

    fn find_objects(
        &self,
        slot_id: SlotId,
        attributes: &AttributeList,
        callback: FindObjectsCallback,
    ) {
        current_session(&self.inner).find_objects(
            slot_id,
            serialize_to_bytes(attributes),
            DEFAULT_ATTEMPTS,
            callback,
        );
    }

    fn sign(
        &self,
        slot_id: SlotId,
        mechanism_type: u64,
        mechanism_parameter: &[u8],
        key_handle: ObjectHandle,
        data: Vec<u8>,
        callback: SignCallback,
    ) {
        current_session(&self.inner).sign(
            slot_id,
            Mechanism {
                mechanism_type,
                parameter: mechanism_parameter.to_vec(),
            },
            key_handle,
            data,
            DEFAULT_ATTEMPTS,
            callback,
        );
    }

    fn generate_key_pair(
        &self,
        slot_id: SlotId,
        mechanism_type: u64,
        mechanism_parameter: &[u8],
        public_key_attributes: &AttributeList,
        private_key_attributes: &AttributeList,
        callback: SessionGenerateKeyPairCallback,
    ) {
        current_session(&self.inner).generate_key_pair(
            slot_id,
            Mechanism {
                mechanism_type,
                parameter: mechanism_parameter.to_vec(),
            },
            serialize_to_bytes(public_key_attributes),
            serialize_to_bytes(private_key_attributes),
            DEFAULT_ATTEMPTS,
            callback,
        );
    }
}

#[cfg(test)]
#[path = "high_level_chaps_client_tests.rs"]
mod tests;
