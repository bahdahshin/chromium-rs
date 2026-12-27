// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the methods of `chromeos/ash/components/dbus/chaps/chaps_client.h`
//! that the Kcer chaps clients call.
//!
//! The C++ class is the D-Bus client of the chaps daemon. Its implementation,
//! `chaps_client.cc`, is not in this slice, and D-Bus is in no crate. So the
//! client is a trait. The Kcer clients take it as a type parameter, and the tests
//! use a fake. The methods that no Kcer client calls (`GetSlotList`,
//! `CloseSession`, `EncryptInit`, `Encrypt`, `DecryptInit`, `Decrypt`,
//! `WrapKey`, `UnwrapKey`, `DeriveKey`) are not in the trait.
//!
//! The callbacks are `Box<dyn FnOnce>`, as the C++ callbacks are `OnceCallback`.
//! Each one runs once, and the D-Bus layer calls it when the reply arrives. The
//! C++ `const std::vector<uint8_t>&` arguments are slices.

/// `ChapsClient::ArrayOfUint64Callback`.
pub type ArrayOfUint64Callback = Box<dyn FnOnce(Vec<u64>, u32)>;
/// `ChapsClient::Uint64Callback`.
pub type Uint64Callback = Box<dyn FnOnce(u64, u32)>;
/// `ChapsClient::ResultCodeCallback`.
pub type ResultCodeCallback = Box<dyn FnOnce(u32)>;
/// `ChapsClient::DataCallback`: the actual output length, the data and the code.
pub type DataCallback = Box<dyn FnOnce(u64, Vec<u8>, u32)>;
/// `ChapsClient::GetAttributeValueCallback`. The attributes are serialized.
pub type GetAttributeValueCallback = Box<dyn FnOnce(Vec<u8>, u32)>;
/// `ChapsClient::GenerateKeyPairCallback`.
pub type GenerateKeyPairCallback = Box<dyn FnOnce(u64, u64, u32)>;

/// The D-Bus client of the chaps daemon. See the module documentation.
pub trait ChapsClient {
    /// PKCS #11 v2.20 section 11.5 page 111.
    fn get_mechanism_list(&self, slot_id: u64, callback: ArrayOfUint64Callback);

    /// PKCS #11 v2.20 section 11.6 page 117.
    fn open_session(&self, slot_id: u64, flags: u64, callback: Uint64Callback);

    /// PKCS #11 v2.20 section 11.7 page 128. `attributes` is a serialized
    /// `chaps::AttributeList`.
    fn create_object(&self, session_id: u64, attributes: &[u8], callback: Uint64Callback);

    /// PKCS #11 v2.20 section 11.7 page 131.
    fn destroy_object(&self, session_id: u64, object_handle: u64, callback: ResultCodeCallback);

    /// PKCS #11 v2.20 section 11.7 page 133.
    fn get_attribute_value(
        &self,
        session_id: u64,
        object_handle: u64,
        attributes_query: &[u8],
        callback: GetAttributeValueCallback,
    );

    /// PKCS #11 v2.20 section 11.7 page 135.
    fn set_attribute_value(
        &self,
        session_id: u64,
        object_handle: u64,
        attributes: &[u8],
        callback: ResultCodeCallback,
    );

    /// PKCS #11 v2.20 section 11.7 page 136.
    fn find_objects_init(&self, session_id: u64, attributes: &[u8], callback: ResultCodeCallback);

    /// PKCS #11 v2.20 section 11.7 page 137.
    fn find_objects(&self, session_id: u64, max_object_count: u64, callback: ArrayOfUint64Callback);

    /// PKCS #11 v2.20 section 11.7 page 138.
    fn find_objects_final(&self, session_id: u64, callback: ResultCodeCallback);

    /// PKCS #11 v2.20 section 11.11 page 152.
    fn sign_init(
        &self,
        session_id: u64,
        mechanism_type: u64,
        mechanism_parameter: &[u8],
        key_handle: u64,
        callback: ResultCodeCallback,
    );

    /// PKCS #11 v2.20 section 11.11 page 153.
    fn sign(&self, session_id: u64, data: &[u8], max_out_length: u64, callback: DataCallback);

    /// PKCS #11 v2.20 section 11.14 page 176.
    fn generate_key_pair(
        &self,
        session_id: u64,
        mechanism_type: u64,
        mechanism_parameter: &[u8],
        public_attributes: &[u8],
        private_attributes: &[u8],
        callback: GenerateKeyPairCallback,
    );
}
