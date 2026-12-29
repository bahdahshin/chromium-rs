// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/virtual_fido_device.h` and
//! `device/fido/virtual_fido_device.cc`: a software CTAP authenticator whose
//! registrations live in a shared [`State`].
//!
//! The C++ code calls BoringSSL and the `crypto::keypair`, `crypto::sign`,
//! `crypto::cose` and `net::x509_util` functions directly. Here those calls are
//! the trait [`VirtualKeys`], which the caller supplies, and the key type `K`
//! is a type parameter. The hashes go through `crypto_s1::primitives`, the
//! random bytes through `third_party_api::crypto::SecureRandom`, and the AEAD of
//! the large blobs through `crypto_s2::aead::AeadLibrary`.
//!
//! Shared state is an `Rc<RefCell<State<K>>>`. A method that changes the state
//! and then notifies observers ends its `RefMut` before it calls them. The
//! notification of `store_new_key` runs while the state is borrowed for
//! reading, so an observer may call `VirtualFidoDevice::get_id`,
//! `device_transport` or `new_reference_to_state`, but it must not call
//! `mutable_state` or `find_registration_data`, which borrow the state for
//! writing and would panic.

use std::cell::{RefCell, RefMut};
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::strings::hex_encode;
use chromium_base::time::{Clock, Time, TimeDelta};
use components_cbor_s1::values::{ArrayValue, Value};
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use crypto_s1::random::rand_bytes;
use crypto_s2::aead::AeadLibrary;
use device_fido_s1::fido_constants::{
    CoseAlgorithmIdentifier, CredProtect, CtapDeviceResponseCode, BOGUS_APP_PARAM, DUMMY_RP_ID,
    MIN_PIN_LENGTH, RP_ID_HASH_LENGTH,
};
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s4::public_key::PublicKey;
use device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
use device_fido_s4::public_key_credential_user_entity::PublicKeyCredentialUserEntity;
use device_fido_s5::large_blob::{
    LargeBlob, LargeBlobArrayReader, LargeBlobArrayWriter, LargeBlobData,
};
use device_fido_s5::public_key_credential_rp_entity::PublicKeyCredentialRpEntity;
use device_fido_s6::ctap_get_assertion_request::CtapGetAssertionRequest;
use device_fido_s7::ctap_make_credential_request::CtapMakeCredentialRequest;
use device_fido_s8::fido_device::DeviceCallback;
use net_cert_s3::x509_util::Extension;
use third_party_api::crypto::SecureRandom;

/// `kMaxPinRetries`.
pub const MAX_PIN_RETRIES: i32 = 8;
/// `kMaxUvRetries`.
pub const MAX_UV_RETRIES: i32 = 5;

/// The serial number of the attestation certificate.
const ATTESTATION_CERT_SERIAL_NUMBER: u32 = 1;

/// The example attestation private key from the U2F spec, PKCS.8 encoded
/// without encryption. `kAttestationKey` in the C++ code.
const ATTESTATION_KEY: [u8; 138] = [
    0x30, 0x81, 0x87, 0x02, 0x01, 0x00, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02,
    0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x04, 0x6d, 0x30, 0x6b, 0x02,
    0x01, 0x01, 0x04, 0x20, 0xf3, 0xfc, 0xcc, 0x0d, 0x00, 0xd8, 0x03, 0x19, 0x54, 0xf9, 0x08, 0x64,
    0xd4, 0x3c, 0x24, 0x7f, 0x4b, 0xf5, 0xf0, 0x66, 0x5c, 0x6b, 0x50, 0xcc, 0x17, 0x74, 0x9a, 0x27,
    0xd1, 0xcf, 0x76, 0x64, 0xa1, 0x44, 0x03, 0x42, 0x00, 0x04, 0x8d, 0x61, 0x7e, 0x65, 0xc9, 0x50,
    0x8e, 0x64, 0xbc, 0xc5, 0x67, 0x3a, 0xc8, 0x2a, 0x67, 0x99, 0xda, 0x3c, 0x14, 0x46, 0x68, 0x2c,
    0x25, 0x8c, 0x46, 0x3f, 0xff, 0xdf, 0x58, 0xdf, 0xd2, 0xfa, 0x3e, 0x6c, 0x37, 0x8b, 0x53, 0xd7,
    0x95, 0xc4, 0xa4, 0xdf, 0xfb, 0x41, 0x99, 0xed, 0xd7, 0x86, 0x2f, 0x23, 0xab, 0xaf, 0x02, 0x03,
    0xb4, 0xb8, 0x91, 0x1b, 0xa0, 0x56, 0x99, 0x94, 0xe1, 0x01,
];
const DEFAULT_LARGE_BLOB_ARRAY: [u8; 17] = [
    0x80, 0x76, 0xbe, 0x8b, 0x52, 0x8d, 0x00, 0x75, 0xf7, 0xaa, 0xe9, 0x8d, 0x6f, 0xa5, 0x7a, 0x6d,
    0x3c,
];

/// The kinds of key that the virtual authenticator makes or reads. Each one is a
/// key library type: P-256 and P-384 keys for ECDSA, a 2048-bit RSA key, an
/// Ed25519 key and the three ML-DSA key sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    EcP256,
    EcP384,
    Rsa,
    Ed25519,
    MlDsa44,
    MlDsa65,
    MlDsa87,
}

impl KeyKind {
    /// Whether the key is an elliptic-curve key of a kind that this crate
    /// uses. `crypto::keypair::PrivateKey::IsEc` also accepts P-521.
    pub fn is_ec(self) -> bool {
        matches!(self, KeyKind::EcP256 | KeyKind::EcP384)
    }
}

/// The key operations that the C++ code takes from `crypto::keypair`,
/// `crypto::sign`, `crypto::cose` and `net::x509_util`. The key type `K` is
/// the key of the library. The implementation must be the real library, since
/// the keys are used for signatures that other software checks.
pub trait VirtualKeys<K> {
    /// `crypto::keypair::PrivateKey::Generate*`. Returns `None` if the library
    /// fails.
    fn generate(&self, kind: KeyKind) -> Option<K>;
    /// The kind of `key`, or `None` if it is not one of the kinds of
    /// [`KeyKind`].
    fn key_kind(&self, key: &K) -> Option<KeyKind>;
    /// `crypto::keypair::PrivateKey::FromPrivateKeyInfo`.
    fn parse_pkcs8(&self, pkcs8: &[u8]) -> Option<K>;
    /// `GetPKCS8PrivateKey`'s library call: the private key in PKCS#8 form.
    fn to_pkcs8(&self, key: &K) -> Vec<u8>;
    /// `ToUncompressedX962Point`.
    fn to_x962_point(&self, key: &K) -> Vec<u8>;
    /// `crypto::sign::Sign` with the scheme of `kind`: ECDSA with SHA-256 for
    /// P-256, ECDSA with SHA-384 for P-384, RSA PKCS#1 with SHA-256, Ed25519 or
    /// ML-DSA.
    fn sign(&self, kind: KeyKind, key: &K, message: &[u8]) -> Vec<u8>;
    /// Returns the COSE key (`crypto::PublicKeyToCoseKey`) and the
    /// SubjectPublicKeyInfo DER (`ToSubjectPublicKeyInfo`) of the public key.
    fn public_key_encodings(&self, key: &K) -> (Vec<u8>, Vec<u8>);
    /// `net::x509_util::CreateSelfSignedCert` with SHA-256 and `key`. Returns
    /// the DER certificate, or `None` on failure.
    fn attestation_certificate(
        &self,
        key: &K,
        subject: &str,
        serial_number: u32,
        not_valid_before: Time,
        not_valid_after: Time,
        extensions: &[Extension],
    ) -> Option<Vec<u8>>;
}

/// The COSE algorithms, in the order of the enum.
const ALL_ALGORITHMS: [CoseAlgorithmIdentifier; 9] = [
    CoseAlgorithmIdentifier::Es256,
    CoseAlgorithmIdentifier::Es384,
    CoseAlgorithmIdentifier::Es512,
    CoseAlgorithmIdentifier::Rs256,
    CoseAlgorithmIdentifier::EdDsa,
    CoseAlgorithmIdentifier::MlDsa44,
    CoseAlgorithmIdentifier::MlDsa65,
    CoseAlgorithmIdentifier::MlDsa87,
    CoseAlgorithmIdentifier::InvalidForTesting,
];

/// `static_cast<CoseAlgorithmIdentifier>(algorithm)` for a value that may not
/// be one of the enum values. Returns `None` for other values.
fn algorithm_from_i32(algorithm: i32) -> Option<CoseAlgorithmIdentifier> {
    ALL_ALGORITHMS
        .iter()
        .copied()
        .find(|alg| *alg as i32 == algorithm)
}

/// The key kind that the library uses for `algorithm`, as the switch of
/// `PrivateKey::Sign` and `GenerateKeyForAlgorithm` maps them.
fn key_kind_for_algorithm(algorithm: CoseAlgorithmIdentifier) -> Option<KeyKind> {
    match algorithm {
        CoseAlgorithmIdentifier::Es256 => Some(KeyKind::EcP256),
        CoseAlgorithmIdentifier::Es384 => Some(KeyKind::EcP384),
        CoseAlgorithmIdentifier::Rs256 => Some(KeyKind::Rsa),
        CoseAlgorithmIdentifier::EdDsa => Some(KeyKind::Ed25519),
        CoseAlgorithmIdentifier::MlDsa44 => Some(KeyKind::MlDsa44),
        CoseAlgorithmIdentifier::MlDsa65 => Some(KeyKind::MlDsa65),
        CoseAlgorithmIdentifier::MlDsa87 => Some(KeyKind::MlDsa87),
        // Es512 is NOTREACHED in C++, and InvalidForTesting has no library key.
        CoseAlgorithmIdentifier::Es512 | CoseAlgorithmIdentifier::InvalidForTesting => None,
    }
}

/// `GenerateKeyForAlgorithm`.
fn generate_key_for_algorithm<K>(
    keys: &dyn VirtualKeys<K>,
    algorithm: CoseAlgorithmIdentifier,
) -> Option<K> {
    // Es512 is NOTREACHED in C++. Here it gives no key, as InvalidForTesting does.
    let kind = key_kind_for_algorithm(algorithm)?;
    keys.generate(kind)
}

/// `algorithm` of a key, as `FromPKCS8` maps the key kinds. Returns `None` for
/// the kinds that it does not accept.
fn algorithm_for_key_kind(kind: KeyKind) -> CoseAlgorithmIdentifier {
    match kind {
        KeyKind::EcP256 => CoseAlgorithmIdentifier::Es256,
        KeyKind::EcP384 => CoseAlgorithmIdentifier::Es384,
        KeyKind::Rsa => CoseAlgorithmIdentifier::Rs256,
        KeyKind::Ed25519 => CoseAlgorithmIdentifier::EdDsa,
        KeyKind::MlDsa44 => CoseAlgorithmIdentifier::MlDsa44,
        KeyKind::MlDsa65 => CoseAlgorithmIdentifier::MlDsa65,
        KeyKind::MlDsa87 => CoseAlgorithmIdentifier::MlDsa87,
    }
}

/// `VirtualFidoDevice::PrivateKey`: a private key of one COSE algorithm.
pub struct PrivateKey<K> {
    /// `key_`. This is only `None` if `algorithm_` is `InvalidForTesting`.
    key: Option<K>,
    /// `algorithm_`.
    algorithm: CoseAlgorithmIdentifier,
}

impl<K> PrivateKey<K> {
    /// `IsAlgorithmSupported`: true for the algorithms that the virtual
    /// authenticator supports, which are all except Es512.
    pub fn is_algorithm_supported(algorithm: i32) -> bool {
        matches!(
            algorithm_from_i32(algorithm),
            Some(
                CoseAlgorithmIdentifier::Es256
                    | CoseAlgorithmIdentifier::Es384
                    | CoseAlgorithmIdentifier::Rs256
                    | CoseAlgorithmIdentifier::EdDsa
                    | CoseAlgorithmIdentifier::MlDsa44
                    | CoseAlgorithmIdentifier::MlDsa65
                    | CoseAlgorithmIdentifier::MlDsa87
                    | CoseAlgorithmIdentifier::InvalidForTesting
            )
        )
    }

    /// `FromPKCS8`: parses `pkcs8_private_key` and returns the key. Returns
    /// `None` if parsing fails or if the key type is unsupported.
    pub fn from_pkcs8(keys: &dyn VirtualKeys<K>, pkcs8_private_key: &[u8]) -> Option<Box<Self>> {
        let key = keys.parse_pkcs8(pkcs8_private_key)?;
        let kind = keys.key_kind(&key)?;
        Some(Box::new(Self {
            key: Some(key),
            algorithm: algorithm_for_key_kind(kind),
        }))
    }

    /// `PrivateKey(CoseAlgorithmIdentifier)`: creates a new key for
    /// `algorithm`.
    pub fn new(keys: &dyn VirtualKeys<K>, algorithm: CoseAlgorithmIdentifier) -> Self {
        Self {
            key: generate_key_for_algorithm(keys, algorithm),
            algorithm,
        }
    }

    /// `algorithm()`: the COSE algorithm identifier of this key.
    pub fn algorithm(&self) -> CoseAlgorithmIdentifier {
        self.algorithm
    }

    /// `Sign`: a signature over `message`. For `InvalidForTesting` the result
    /// is the bytes "sig".
    pub fn sign(&self, keys: &dyn VirtualKeys<K>, message: &[u8]) -> Vec<u8> {
        match self.algorithm {
            CoseAlgorithmIdentifier::InvalidForTesting => b"sig".to_vec(),
            // NOTREACHED in C++, and no key of this algorithm is made.
            CoseAlgorithmIdentifier::Es512 => Vec::new(),
            algorithm => match (&self.key, key_kind_for_algorithm(algorithm)) {
                (Some(key), Some(kind)) => keys.sign(kind, key, message),
                // Without a key there is no signature. The constructors never
                // make such a key for these algorithms.
                _ => Vec::new(),
            },
        }
    }

    /// `GetX962PublicKey`: the elliptic-curve public key in X9.62 form. It is
    /// a CHECK that the key is an EC key.
    ///
    /// # Panics
    ///
    /// Panics if the key is not an elliptic-curve key.
    pub fn get_x962_public_key(&self, keys: &dyn VirtualKeys<K>) -> Vec<u8> {
        let key = self.key.as_ref();
        assert!(
            key.is_some_and(|k| keys.key_kind(k).is_some_and(KeyKind::is_ec)),
            "GetX962PublicKey needs an elliptic-curve key"
        );
        match key {
            Some(key) => keys.to_x962_point(key),
            None => Vec::new(),
        }
    }

    /// `GetPKCS8PrivateKey`: the private key in PKCS#8 form. It is empty for
    /// `InvalidForTesting`.
    pub fn get_pkcs8_private_key(&self, keys: &dyn VirtualKeys<K>) -> Vec<u8> {
        if self.algorithm == CoseAlgorithmIdentifier::InvalidForTesting {
            return Vec::new();
        }
        match &self.key {
            Some(key) => keys.to_pkcs8(key),
            None => Vec::new(),
        }
    }

    /// `GetPublicKey`: the public key of this private key. For
    /// `InvalidForTesting` the COSE key is a CBOR map of the algorithm and of
    /// the key type, both `InvalidForTesting`, and there is no DER key.
    ///
    /// Returns `None` if the key is missing, or if the CBOR encoder fails.
    pub fn get_public_key(&self, keys: &dyn VirtualKeys<K>) -> Option<PublicKey> {
        let invalid = CoseAlgorithmIdentifier::InvalidForTesting as i32;
        if self.algorithm == CoseAlgorithmIdentifier::InvalidForTesting {
            // CoseKeyKey::kAlg is 3 and CoseKeyKey::kKty is 1. The C++ map is
            // ordered by key, so kKty comes first.
            let mut map = components_cbor_s1::values::MapValue::new();
            map.insert(Value::Integer(1), Value::Integer(i64::from(invalid)));
            map.insert(Value::Integer(3), Value::Integer(i64::from(invalid)));
            let map = Value::Map(map);
            let cose = components_cbor_s1::writer::Writer::write_with_config(
                (&map).into(),
                &components_cbor_s1::writer::Config::default(),
            )?;
            return Some(PublicKey::new(invalid, &cose, None));
        }
        let key = self.key.as_ref()?;
        let (cose_key_bytes, der_bytes) = keys.public_key_encodings(key);
        Some(PublicKey::new(
            self.algorithm as i32,
            &cose_key_bytes,
            Some(der_bytes),
        ))
    }
}

/// `VirtualFidoDevice::RegistrationData`: one registered key on the virtual
/// authenticator.
pub struct RegistrationData<K> {
    /// `private_key`.
    pub private_key: Box<PrivateKey<K>>,
    /// `application_parameter`: the SHA-256 hash of the RP ID.
    pub application_parameter: [u8; RP_ID_HASH_LENGTH],
    /// `counter`.
    pub counter: Option<u32>,
    /// `is_resident`.
    pub is_resident: bool,
    /// `backup_eligible`.
    pub backup_eligible: bool,
    /// `backup_state`.
    pub backup_state: bool,
    /// `is_u2f`: true if the credential was created via a U2F interface.
    pub is_u2f: bool,
    /// `protection`.
    pub protection: CredProtect,
    /// `user`. Only valid if `is_resident` is true.
    pub user: Option<PublicKeyCredentialUserEntity>,
    /// `rp`. Only valid if `is_resident` is true.
    pub rp: Option<PublicKeyCredentialRpEntity>,
    /// `hmac_key`: present iff the credential has the hmac_secret extension.
    /// The first key is for non-UV, and the second for UV.
    pub hmac_key: Option<([u8; 32], [u8; 32])>,
    /// `large_blob`.
    pub large_blob: Option<LargeBlob>,
    /// `large_blob_key`.
    pub large_blob_key: Option<[u8; 32]>,
    /// `cred_blob`.
    pub cred_blob: Option<Vec<u8>>,
    /// `provider_name`: the custom provider name for this credential.
    pub provider_name: Option<String>,
    /// `cmtg_keys`: the CMTG keys associated to this credential.
    pub cmtg_keys: Vec<Box<PrivateKey<K>>>,
    /// `selected_cmtg_key_index`. If this is at least the number of CMTG keys,
    /// it is reset to 0.
    pub selected_cmtg_key_index: usize,
    /// `generate_cmtg_key_on_next_operation`: if true, a new CMTG key is made on
    /// the next operation.
    pub generate_cmtg_key_on_next_operation: bool,
    /// `creation_order`: the sequence number assigned when the credential is
    /// stored.
    pub creation_order: u64,
}

impl<K> RegistrationData<K> {
    /// The members with their C++ default values, other than the key, the
    /// application parameter and the counter.
    fn with_parts(
        private_key: Box<PrivateKey<K>>,
        application_parameter: [u8; RP_ID_HASH_LENGTH],
        counter: Option<u32>,
    ) -> Self {
        Self {
            private_key,
            application_parameter,
            counter,
            is_resident: false,
            backup_eligible: false,
            backup_state: false,
            is_u2f: false,
            protection: CredProtect::UvOptional,
            user: None,
            rp: None,
            hmac_key: None,
            large_blob: None,
            large_blob_key: None,
            cred_blob: None,
            provider_name: None,
            cmtg_keys: Vec::new(),
            selected_cmtg_key_index: 0,
            generate_cmtg_key_on_next_operation: false,
            creation_order: 0,
        }
    }

    /// `RegistrationData()`: the default constructor. Its private key is an
    /// ES256 key, which is made by `keys`.
    pub fn new_default(keys: &dyn VirtualKeys<K>) -> Self {
        Self::with_parts(
            Box::new(PrivateKey::new(keys, CoseAlgorithmIdentifier::Es256)),
            [0; RP_ID_HASH_LENGTH],
            Some(0),
        )
    }

    /// `RegistrationData(const std::string& rp_id)`: the application parameter
    /// is the SHA-256 hash of `rp_id`, and the private key is a new ES256 key.
    pub fn for_rp_id(keys: &dyn VirtualKeys<K>, primitives: &dyn Primitives, rp_id: &str) -> Self {
        Self::with_parts(
            Box::new(PrivateKey::new(keys, CoseAlgorithmIdentifier::Es256)),
            sha256(primitives, rp_id.as_bytes()),
            Some(0),
        )
    }

    /// `RegistrationData(private_key, application_parameter, counter)`.
    pub fn with_key(
        private_key: Box<PrivateKey<K>>,
        application_parameter: [u8; RP_ID_HASH_LENGTH],
        counter: Option<u32>,
    ) -> Self {
        Self::with_parts(private_key, application_parameter, counter)
    }
}

/// `VirtualFidoDevice::Credential`: a credential ID and its registration.
pub type Credential<'a, K> = (&'a [u8], &'a RegistrationData<K>);

/// `VirtualFidoDevice::Observer`.
pub trait Observer<K> {
    /// `OnCredentialCreated`.
    fn on_credential_created(&self, credential: Credential<'_, K>);
    /// `OnCredentialDeleted`.
    fn on_credential_deleted(&self, credential_id: &[u8]);
    /// `OnCredentialUpdated`.
    fn on_credential_updated(&self, credential: Credential<'_, K>);
    /// `OnAssertion`.
    fn on_assertion(&self, credential: Credential<'_, K>);
}

/// The key of a non-resident registration map: the credential ID.
pub type CredentialId = Vec<u8>;
/// The application parameter of a registration.
pub type RpIdHash = [u8; RP_ID_HASH_LENGTH];
/// The user ID of a resident registration.
pub type UserId = Vec<u8>;
/// `State::NonResidentRegistrationsMap`.
pub type NonResidentRegistrationsMap<K> = BTreeMap<CredentialId, RegistrationData<K>>;
/// `State::ResidentCredentialEntry`.
pub type ResidentCredentialEntry<K> = (CredentialId, RegistrationData<K>);
/// `State::ResidentRegistrationsKey`.
pub type ResidentRegistrationsKey = (RpIdHash, UserId);
/// `State::ResidentRegistrationsMap`.
pub type ResidentRegistrationsMap<K> =
    BTreeMap<ResidentRegistrationsKey, Vec<ResidentCredentialEntry<K>>>;
/// `State::SimulatePressCallback`. It is given the device.
pub type SimulatePressCallback<K> = Rc<dyn Fn(&VirtualFidoDevice<K>) -> bool>;

/// `VirtualFidoDevice::State`: the state that the devices that share it see.
pub struct State<K> {
    /// `attestation_cert_common_name`.
    pub attestation_cert_common_name: String,
    /// `individual_attestation_cert_common_name`.
    pub individual_attestation_cert_common_name: String,
    /// `non_resident_registrations`: keyed on the credential ID.
    pub non_resident_registrations: NonResidentRegistrationsMap<K>,
    /// `resident_registrations`: keyed on (RP ID hash, user ID).
    pub resident_registrations: ResidentRegistrationsMap<K>,
    /// `simulate_press_callback`.
    pub simulate_press_callback: Option<SimulatePressCallback<K>>,
    /// `simulate_invalid_response`.
    pub simulate_invalid_response: bool,
    /// `self_attestation`.
    pub self_attestation: bool,
    /// `non_zero_aaguid_with_self_attestation`.
    pub non_zero_aaguid_with_self_attestation: bool,
    /// `u2f_invalid_signature`.
    pub u2f_invalid_signature: bool,
    /// `u2f_invalid_public_key`.
    pub u2f_invalid_public_key: bool,
    /// `ctap2_invalid_signature`.
    pub ctap2_invalid_signature: bool,
    /// `unset_uv_bit`.
    pub unset_uv_bit: bool,
    /// `unset_up_bit`.
    pub unset_up_bit: bool,
    /// `simulate_cmtg_key_failure`.
    pub simulate_cmtg_key_failure: bool,
    /// `default_backup_eligibility`.
    pub default_backup_eligibility: bool,
    /// `default_backup_state`.
    pub default_backup_state: bool,
    /// `maximum_credential_count_per_rp_and_user`. At least 1.
    pub maximum_credential_count_per_rp_and_user: usize,
    /// `pin_retries`.
    pub pin_retries: i32,
    /// `pin_retries_since_insertion`.
    pub pin_retries_since_insertion: i32,
    /// `soft_locked`.
    pub soft_locked: bool,
    /// `pin`: empty if no PIN is set.
    pub pin: String,
    /// `ecdh_key`. Not expected to be set externally.
    pub ecdh_key: Option<K>,
    /// `pin_token`.
    pub pin_token: [u8; 32],
    /// `pin_uv_token_permissions`.
    pub pin_uv_token_permissions: u8,
    /// `pin_uv_token_rpid`.
    pub pin_uv_token_rpid: Option<String>,
    /// `force_pin_change`.
    pub force_pin_change: bool,
    /// `min_pin_length`.
    pub min_pin_length: u32,
    /// `uv_retries`.
    pub uv_retries: i32,
    /// `fingerprints_enrolled`.
    pub fingerprints_enrolled: bool,
    /// `bio_enrollment_provisioned`.
    pub bio_enrollment_provisioned: bool,
    /// `bio_current_template_id`.
    pub bio_current_template_id: Option<u8>,
    /// `bio_remaining_samples`.
    pub bio_remaining_samples: u8,
    /// `bio_templates`.
    pub bio_templates: BTreeMap<u8, String>,
    /// `bio_enrollment_next_sample_error`.
    pub bio_enrollment_next_sample_error: bool,
    /// `bio_enrollment_next_sample_timeout`.
    pub bio_enrollment_next_sample_timeout: bool,
    /// `next_creation_order`.
    pub next_creation_order: u64,
    /// `allow_list_history`.
    pub allow_list_history: Vec<Vec<PublicKeyCredentialDescriptor>>,
    /// `last_get_assertion_request`.
    pub last_get_assertion_request: Option<CtapGetAssertionRequest>,
    /// `last_make_credential_request`.
    pub last_make_credential_request: Option<CtapMakeCredentialRequest<K>>,
    /// `exclude_list_history`.
    pub exclude_list_history: Vec<Vec<PublicKeyCredentialDescriptor>>,
    /// `cancel_response_code`.
    pub cancel_response_code: CtapDeviceResponseCode,
    /// `large_blob`: the large-blob array.
    pub large_blob: Vec<u8>,
    /// `transport`.
    pub transport: FidoTransportProtocol,
    /// `transact_callback`: the callback that is waiting for a response.
    pub transact_callback: Option<DeviceCallback>,
    /// `device_id_override`.
    pub device_id_override: Option<String>,
    /// The observers. They are held weakly.
    observers: Rc<ObserverList<dyn Observer<K>>>,
}

/// The default large-blob array, as an array of the bytes of `kDefaultLargeBlobArray`.
fn default_large_blob_array() -> Vec<u8> {
    DEFAULT_LARGE_BLOB_ARRAY.to_vec()
}

impl<K> Default for State<K> {
    /// `State()`.
    fn default() -> Self {
        Self {
            attestation_cert_common_name: "Batch Certificate".to_string(),
            individual_attestation_cert_common_name: "Individual Certificate".to_string(),
            non_resident_registrations: BTreeMap::new(),
            resident_registrations: BTreeMap::new(),
            simulate_press_callback: None,
            simulate_invalid_response: false,
            self_attestation: false,
            non_zero_aaguid_with_self_attestation: false,
            u2f_invalid_signature: false,
            u2f_invalid_public_key: false,
            ctap2_invalid_signature: false,
            unset_uv_bit: false,
            unset_up_bit: false,
            simulate_cmtg_key_failure: false,
            default_backup_eligibility: false,
            default_backup_state: false,
            maximum_credential_count_per_rp_and_user: 1,
            pin_retries: MAX_PIN_RETRIES,
            pin_retries_since_insertion: 0,
            soft_locked: false,
            pin: String::new(),
            ecdh_key: None,
            pin_token: [0; 32],
            pin_uv_token_permissions: 0,
            pin_uv_token_rpid: None,
            force_pin_change: false,
            min_pin_length: MIN_PIN_LENGTH,
            uv_retries: MAX_UV_RETRIES,
            fingerprints_enrolled: false,
            bio_enrollment_provisioned: false,
            bio_current_template_id: None,
            bio_remaining_samples: 4,
            bio_templates: BTreeMap::new(),
            bio_enrollment_next_sample_error: false,
            bio_enrollment_next_sample_timeout: false,
            next_creation_order: 0,
            allow_list_history: Vec::new(),
            last_get_assertion_request: None,
            last_make_credential_request: None,
            exclude_list_history: Vec::new(),
            cancel_response_code: CtapDeviceResponseCode::Ctap2ErrKeepAliveCancel,
            large_blob: default_large_blob_array(),
            transport: FidoTransportProtocol::UsbHumanInterfaceDevice,
            transact_callback: None,
            device_id_override: None,
            observers: Rc::new(ObserverList::default()),
        }
    }
}

impl<K> State<K> {
    /// `State()`: the default state.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddObserver`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn Observer<K>>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer<K>>) {
        self.observers.remove(observer);
    }

    /// `NotifyCredentialCreated`.
    pub fn notify_credential_created(&self, credential: Credential<'_, K>) {
        self.observers
            .notify(|observer| observer.on_credential_created(credential));
    }

    /// `NotifyCredentialDeleted`.
    pub fn notify_credential_deleted(&self, credential_id: &[u8]) {
        self.observers
            .notify(|observer| observer.on_credential_deleted(credential_id));
    }

    /// `NotifyCredentialUpdated`.
    pub fn notify_credential_updated(&self, credential: Credential<'_, K>) {
        self.observers
            .notify(|observer| observer.on_credential_updated(credential));
    }

    /// `NotifyAssertion`.
    pub fn notify_assertion(&self, credential: Credential<'_, K>) {
        self.observers
            .notify(|observer| observer.on_assertion(credential));
    }

    /// `FindRegistration`: looks up a registration by `credential_id` across
    /// the resident and the non-resident registrations. Returns `None` if none
    /// is found.
    pub fn find_registration(&mut self, credential_id: &[u8]) -> Option<&mut RegistrationData<K>> {
        if self.non_resident_registrations.contains_key(credential_id) {
            return self.non_resident_registrations.get_mut(credential_id);
        }
        for entries in self.resident_registrations.values_mut() {
            for entry in entries.iter_mut() {
                if entry.0.as_slice() == credential_id {
                    return Some(&mut entry.1);
                }
            }
        }
        None
    }

    /// `EraseRegistration`: erases a registration by `credential_id`. Returns
    /// true if one was found and erased. No observer is notified.
    pub fn erase_registration(&mut self, credential_id: &[u8]) -> bool {
        if self
            .non_resident_registrations
            .remove(credential_id)
            .is_some()
        {
            return true;
        }
        let mut erased = false;
        let mut emptied_key = None;
        for (key, entries) in self.resident_registrations.iter_mut() {
            if let Some(position) = entries
                .iter()
                .position(|entry| entry.0.as_slice() == credential_id)
            {
                entries.remove(position);
                erased = true;
                if entries.is_empty() {
                    emptied_key = Some(key.clone());
                }
                break;
            }
        }
        // C++ removes the map entry of a (RP ID hash, user ID) pair that has no
        // credentials left.
        if let Some(key) = emptied_key {
            self.resident_registrations.remove(&key);
        }
        erased
    }

    /// `ClearRegistrations`.
    pub fn clear_registrations(&mut self) {
        self.non_resident_registrations.clear();
        self.resident_registrations.clear();
    }

    /// `GetAllRegistrations`: all resident and non-resident registrations.
    pub fn get_all_registrations(&self) -> Vec<Credential<'_, K>> {
        let mut result = Vec::with_capacity(self.num_registrations());
        for (credential_id, registration) in &self.non_resident_registrations {
            result.push((credential_id.as_slice(), registration));
        }
        for entries in self.resident_registrations.values() {
            for (credential_id, registration) in entries {
                result.push((credential_id.as_slice(), registration));
            }
        }
        result
    }

    /// `NumRegistrations`: the number of resident and non-resident
    /// registrations.
    pub fn num_registrations(&self) -> usize {
        self.non_resident_registrations.len() + self.num_resident_registrations()
    }

    /// `NumResidentRegistrations`.
    pub fn num_resident_registrations(&self) -> usize {
        self.resident_registrations.values().map(Vec::len).sum()
    }

    /// `InjectRegistration(credential_id, registration)`. Returns true on
    /// success, and false if a credential with the ID already exists, or if a
    /// resident (RP ID, user ID) pair already has the maximum number of
    /// credentials.
    ///
    /// # Panics
    ///
    /// Panics if the maximum count is 0 or if a resident registration has no
    /// user. These are CHECKs in C++.
    pub fn inject_registration(
        &mut self,
        credential_id: &[u8],
        mut registration: RegistrationData<K>,
    ) -> bool {
        if self.find_registration(credential_id).is_some() {
            return false;
        }
        if registration.is_resident {
            assert!(self.maximum_credential_count_per_rp_and_user >= 1);
            assert!(registration.user.is_some());
            let user_id = registration
                .user
                .as_ref()
                .map(|user| user.id.clone())
                .unwrap_or_default();
            let maximum = self.maximum_credential_count_per_rp_and_user;
            let key = (registration.application_parameter, user_id);
            let entries = self.resident_registrations.entry(key).or_default();
            if entries.len() >= maximum {
                return false;
            }
            registration.creation_order = self.next_creation_order;
            self.next_creation_order = self.next_creation_order.wrapping_add(1);
            entries.push((credential_id.to_vec(), registration));
            return true;
        }
        registration.creation_order = self.next_creation_order;
        self.next_creation_order = self.next_creation_order.wrapping_add(1);
        match self
            .non_resident_registrations
            .entry(credential_id.to_vec())
        {
            Entry::Vacant(entry) => {
                entry.insert(registration);
                true
            }
            Entry::Occupied(_) => false,
        }
    }

    /// `InjectRegistration(credential_id, relying_party_id)`: adds a
    /// non-resident registration whose application parameter is valid for the
    /// RP ID. The backup flags are the defaults of the state. Returns false if
    /// the ID already exists.
    pub fn inject_registration_for_rp_id(
        &mut self,
        keys: &dyn VirtualKeys<K>,
        primitives: &dyn Primitives,
        credential_id: &[u8],
        relying_party_id: &str,
    ) -> bool {
        let mut registration = RegistrationData::for_rp_id(keys, primitives, relying_party_id);
        registration.backup_eligible = self.default_backup_eligibility;
        registration.backup_state = self.default_backup_state;
        self.inject_registration(credential_id, registration)
    }

    /// `InjectResidentKey` with a given private key. The application parameter
    /// is the SHA-256 hash of the RP ID.
    pub fn inject_resident_key(
        &mut self,
        primitives: &dyn Primitives,
        credential_id: &[u8],
        rp: PublicKeyCredentialRpEntity,
        user: PublicKeyCredentialUserEntity,
        signature_counter: Option<u32>,
        private_key: Box<PrivateKey<K>>,
    ) -> bool {
        let application_parameter = sha256(primitives, rp.id.as_bytes());
        let mut registration =
            RegistrationData::with_key(private_key, application_parameter, signature_counter);
        registration.is_resident = true;
        registration.rp = Some(rp);
        registration.user = Some(user);
        registration.backup_eligible = self.default_backup_eligibility;
        registration.backup_state = self.default_backup_state;
        self.inject_registration(credential_id, registration)
    }

    /// `InjectResidentKey(credential_id, rp, user)`: as above, with counter 0 and
    /// a new ES256 key made by `keys`.
    pub fn inject_resident_key_with_new_key(
        &mut self,
        keys: &dyn VirtualKeys<K>,
        primitives: &dyn Primitives,
        credential_id: &[u8],
        rp: PublicKeyCredentialRpEntity,
        user: PublicKeyCredentialUserEntity,
    ) -> bool {
        let private_key = Box::new(PrivateKey::new(keys, CoseAlgorithmIdentifier::Es256));
        self.inject_resident_key(primitives, credential_id, rp, user, Some(0), private_key)
    }

    /// `InjectResidentKey(credential_id, relying_party_id, user_id, user_name,
    /// user_display_name)`: builds the RP and user entities from values.
    #[allow(clippy::too_many_arguments)]
    pub fn inject_resident_key_from_values(
        &mut self,
        keys: &dyn VirtualKeys<K>,
        primitives: &dyn Primitives,
        credential_id: &[u8],
        relying_party_id: &str,
        user_id: &[u8],
        user_name: Option<String>,
        user_display_name: Option<String>,
    ) -> bool {
        let rp = PublicKeyCredentialRpEntity::new(relying_party_id.to_string());
        let user = PublicKeyCredentialUserEntity {
            id: user_id.to_vec(),
            name: user_name,
            display_name: user_display_name,
            ..Default::default()
        };
        self.inject_resident_key_with_new_key(keys, primitives, credential_id, rp, user)
    }

    /// `GetLargeBlob`: the large blob of `credential`, if it has one. A blob
    /// that is stored in the large-blob array is decrypted with the key of the
    /// credential. Returns `None` if there is no blob or no key that opens one.
    pub fn get_large_blob<L: AeadLibrary>(
        &self,
        primitives: &dyn Primitives,
        aead: &L,
        credential: &RegistrationData<K>,
    ) -> Option<LargeBlob> {
        if let Some(blob) = &credential.large_blob {
            return Some(blob.clone());
        }
        let key = credential.large_blob_key?;
        let mut reader = LargeBlobArrayReader::new();
        reader.append(&self.large_blob);
        let array = reader.materialize(primitives)?;
        for blob_cbor in &array {
            let Some(data) = LargeBlobData::parse(blob_cbor) else {
                continue;
            };
            if let Some(blob) = data.decrypt(aead, key) {
                return Some(blob);
            }
        }
        None
    }

    /// `InjectLargeBlob`: stores `blob` for `credential`. An earlier blob of
    /// the credential is replaced. If the credential has no key for its blobs,
    /// a new random key is made.
    pub fn inject_large_blob<L: AeadLibrary>(
        &mut self,
        primitives: &dyn Primitives,
        aead: &L,
        rng: &dyn SecureRandom,
        credential: &mut RegistrationData<K>,
        blob: LargeBlob,
    ) {
        let mut reader = LargeBlobArrayReader::new();
        reader.append(&self.large_blob);
        let mut array: ArrayValue = reader.materialize(primitives).unwrap_or_default();
        let key = match credential.large_blob_key {
            Some(key) => {
                array.retain(|blob_cbor| {
                    !LargeBlobData::parse(blob_cbor)
                        .and_then(|data| data.decrypt(aead, key))
                        .is_some()
                });
                key
            }
            None => {
                let mut key = [0; 32];
                rand_bytes(rng, &mut key);
                credential.large_blob_key = Some(key);
                key
            }
        };
        array.push(LargeBlobData::encrypt(aead, rng, key, blob).as_cbor());
        let mut writer = LargeBlobArrayWriter::new(primitives, &array);
        let size = writer.size();
        self.large_blob = writer.pop(size).bytes;
    }

    /// `InjectOpaqueLargeBlob`: appends `blob` to the large-blob array. It need
    /// not have the CBOR structure of a large blob.
    pub fn inject_opaque_large_blob(&mut self, primitives: &dyn Primitives, blob: Value) {
        let mut reader = LargeBlobArrayReader::new();
        reader.append(&self.large_blob);
        let mut array: ArrayValue = reader.materialize(primitives).unwrap_or_default();
        array.push(blob);
        let mut writer = LargeBlobArrayWriter::new(primitives, &array);
        let size = writer.size();
        self.large_blob = writer.pop(size).bytes;
    }

    /// `ClearLargeBlobs`: resets the large-blob array to its default value.
    pub fn clear_large_blobs(&mut self) {
        self.large_blob = default_large_blob_array();
    }
}

/// `VirtualFidoDevice`: a software authenticator that reads and writes a
/// [`State`]. In C++ it is a `FidoDevice`. The transact and cancel functions
/// are left to the devices that derive from it, so this type has inherent
/// methods for the functions that it defines.
pub struct VirtualFidoDevice<K> {
    /// `id_`: the identifier of the device, made when it is constructed.
    id: String,
    /// `state_`.
    state: Rc<RefCell<State<K>>>,
}

impl<K> VirtualFidoDevice<K> {
    /// `VirtualFidoDevice()`: a device with its own state.
    pub fn new(rng: &dyn SecureRandom) -> Self {
        Self::with_state(rng, Rc::new(RefCell::new(State::new())))
    }

    /// `VirtualFidoDevice(scoped_refptr<State>)`: a device that reads and
    /// writes `state`.
    pub fn with_state(rng: &dyn SecureRandom, state: Rc<RefCell<State<K>>>) -> Self {
        Self {
            id: Self::make_virtual_fido_device_id(rng),
            state,
        }
    }

    /// `mutable_state()`. The returned guard must be dropped before the device
    /// is used again, as a second borrow would panic.
    pub fn mutable_state(&self) -> RefMut<'_, State<K>> {
        self.state.borrow_mut()
    }

    /// `NewReferenceToState()`: another handle to the state.
    pub fn new_reference_to_state(&self) -> Rc<RefCell<State<K>>> {
        Rc::clone(&self.state)
    }

    /// `GetId()`: the device ID, unless the state overrides it.
    pub fn get_id(&self) -> String {
        let state = self.state.borrow();
        state
            .device_id_override
            .clone()
            .unwrap_or_else(|| self.id.clone())
    }

    /// `GetAttestationKey()`: the PKCS#8 form of the example attestation key.
    pub fn get_attestation_key() -> Vec<u8> {
        ATTESTATION_KEY.to_vec()
    }

    /// `GenerateAttestationCertificate`: a DER certificate of the attestation
    /// key, self-signed, with the common name of the state. The certificate is
    /// given the transports of the device in an extension when
    /// `include_transports` is set. Returns `None` if the key or the
    /// certificate cannot be made, and also for a transport that C++ treats as
    /// `NOTREACHED` (DeprecatedAoa).
    pub fn generate_attestation_certificate(
        &self,
        keys: &dyn VirtualKeys<K>,
        clock: &dyn Clock,
        individual_attestation_requested: bool,
        include_transports: bool,
    ) -> Option<Vec<u8>> {
        let attestation_key = keys.parse_pkcs8(&Self::get_attestation_key())?;

        // https://fidoalliance.org/specs/fido-u2f-v1.2-ps-20170411/fido-u2f-authenticator-transports-extension-v1.2-ps-20170411.html#fido-u2f-certificate-transports-extension
        const TRANSPORT_TYPES_OID: [u8; 11] = [
            0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0xe5, 0x1c, 0x02, 0x01, 0x01,
        ];
        let transport_bit: u8 = match self.device_transport() {
            FidoTransportProtocol::BluetoothLowEnergy | FidoTransportProtocol::Hybrid => 1,
            FidoTransportProtocol::UsbHumanInterfaceDevice => 2,
            FidoTransportProtocol::NearFieldCommunication | FidoTransportProtocol::SmartCard => 3,
            FidoTransportProtocol::Internal => 4,
            FidoTransportProtocol::DeprecatedAoa => return None,
        };
        // BIT STRING, two bytes long, the number of unused trailing bits, then
        // the transport bit.
        let transport_types_contents: [u8; 4] =
            [3, 2, 8 - transport_bit - 1, 0b1000_0000 >> transport_bit];

        // https://www.w3.org/TR/webauthn/#sctn-packed-attestation-cert-requirements
        // The Basic Constraints extension MUST have the CA component set to
        // false. Since that is the default value, DER requires omitting it.
        // Simply include an empty sequence.
        const BASIC_CONSTRAINTS_OID: [u8; 3] = [0x55, 0x1d, 0x13];
        const BASIC_CONSTRAINTS_CONTENTS: [u8; 2] = [
            0x30, // SEQUENCE
            0x00, // zero bytes long
        ];
        let mut extensions = vec![Extension::new(
            &BASIC_CONSTRAINTS_OID,
            true,
            &BASIC_CONSTRAINTS_CONTENTS,
        )];
        if include_transports {
            extensions.push(Extension::new(
                &TRANSPORT_TYPES_OID,
                false,
                &transport_types_contents,
            ));
        }

        // Make the certificate expire about 20 years from now.
        let expiry_date = clock.now() + TimeDelta::from_days(365 * 20);
        let common_name = {
            let state = self.state.borrow();
            if individual_attestation_requested {
                state.individual_attestation_cert_common_name.clone()
            } else {
                state.attestation_cert_common_name.clone()
            }
        };
        let subject = format!("C=US, O=Chromium, OU=Authenticator Attestation, CN={common_name}");
        keys.attestation_certificate(
            &attestation_key,
            &subject,
            ATTESTATION_CERT_SERIAL_NUMBER,
            Time::from_time_t(1_500_000_000),
            expiry_date,
            &extensions,
        )
    }

    /// `StoreNewKey`: stores a newly made registration under `key_handle`.
    /// Registrations for the dummy RP IDs are not stored, so that they are not
    /// returned by the virtual authenticator API.
    ///
    /// # Panics
    ///
    /// Panics if a non-resident registration with the same key handle exists,
    /// or if a resident registration has no user. These are CHECKs in C++.
    pub fn store_new_key(
        &self,
        primitives: &dyn Primitives,
        key_handle: &[u8],
        mut registration_data: RegistrationData<K>,
    ) {
        let dummy_app_param = sha256(primitives, DUMMY_RP_ID.as_bytes());
        if registration_data.application_parameter == BOGUS_APP_PARAM
            || registration_data.application_parameter == dummy_app_param
        {
            return;
        }

        let is_resident = registration_data.is_resident;
        let resident_key = {
            let mut state = self.state.borrow_mut();
            registration_data.creation_order = state.next_creation_order;
            state.next_creation_order = state.next_creation_order.wrapping_add(1);
            if is_resident {
                assert!(registration_data.user.is_some());
                let user_id = registration_data
                    .user
                    .as_ref()
                    .map(|user| user.id.clone())
                    .unwrap_or_default();
                let key = (registration_data.application_parameter, user_id);
                state
                    .resident_registrations
                    .entry(key.clone())
                    .or_default()
                    .push((key_handle.to_vec(), registration_data));
                Some(key)
            } else {
                let Entry::Vacant(entry) =
                    state.non_resident_registrations.entry(key_handle.to_vec())
                else {
                    panic!("StoreNewKey: CHECK(result.second) failed");
                };
                entry.insert(registration_data);
                None
            }
        };

        // The state is only read from here on, so an observer may read it.
        let state = self.state.borrow();
        let created = match &resident_key {
            Some(key) => state
                .resident_registrations
                .get(key)
                .and_then(|entries| entries.last())
                .map(|entry| &entry.1),
            None => state.non_resident_registrations.get(key_handle),
        };
        if let Some(registration) = created {
            state.notify_credential_created((key_handle, registration));
        }
    }

    /// `FindRegistrationData`: the registration for `key_handle`, if its
    /// application parameter is `application_parameter`. The guard must be
    /// dropped before the device is used again.
    pub fn find_registration_data(
        &self,
        key_handle: &[u8],
        application_parameter: &[u8; RP_ID_HASH_LENGTH],
    ) -> Option<RefMut<'_, RegistrationData<K>>> {
        RefMut::filter_map(self.state.borrow_mut(), |state| {
            state
                .find_registration(key_handle)
                .filter(|registration| registration.application_parameter == *application_parameter)
        })
        .ok()
    }

    /// `SimulatePress`: simulates the user touching the device, and returns
    /// true if the request continues. With no `simulate_press_callback` the
    /// press always happens.
    pub fn simulate_press(&self) -> bool {
        // The callback is cloned out so that it can use the device.
        let callback = self.state.borrow().simulate_press_callback.clone();
        match callback {
            None => true,
            Some(callback) => callback(self),
        }
    }

    /// `TryWink`: a virtual device does not flash, so `callback` runs at once.
    pub fn try_wink(&self, callback: Box<dyn FnOnce()>) {
        callback();
    }

    /// `DeviceTransport`: the transport of the state.
    pub fn device_transport(&self) -> FidoTransportProtocol {
        self.state.borrow().transport
    }

    /// `MakeVirtualFidoDeviceId`: "VirtualFidoDevice-" followed by 32 random
    /// bytes in hexadecimal.
    fn make_virtual_fido_device_id(rng: &dyn SecureRandom) -> String {
        let mut rand_bytes_buf = [0u8; 32];
        rand_bytes(rng, &mut rand_bytes_buf);
        format!("VirtualFidoDevice-{}", hex_encode(&rand_bytes_buf))
    }
}

#[cfg(test)]
mod tests;
