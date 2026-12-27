// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/kcer_token_utils.h` and `.cc`.
//!
//! The C++ class `KcerTokenUtils` hands its callbacks to Chaps, and those run
//! later and call back into the object. A Rust callback cannot borrow `self`,
//! so the object lives in an `Rc`, and every callback keeps a `Weak` to it. The
//! methods that start a Chaps request take `self: &Rc<Self>`. If the object is
//! gone when Chaps answers, the callback is dropped without running, as the
//! C++ `WeakPtr` does.
//!
//! The Chaps client is the trait [`HighLevelChapsClient`]: the C++ class is in
//! `chromeos/ash/components/kcer/chaps/high_level_chaps_client.h`, and its
//! implementation is not in this slice. The BoringSSL key and certificate
//! operations are the traits [`KeyLibrary`] and
//! [`chromeos_ash_s13::kcer::helpers::pkcs12_reader::Pkcs12Library`].

use std::cell::Cell;
use std::rc::Rc;

use chromeos_ash_s13::kcer::helpers::key_helper::{
    der_encode_asn1_octet_string, get_ec_params_der, get_ec_private_key_bytes,
    get_ec_public_key_bytes, is_key_ec_type, is_key_rsa_type, PKey,
};
use chromeos_ash_s13::kcer::helpers::pkcs12_reader::{
    bignum_to_bytes, CertData, KeyData, Pkcs12Library, Pkcs12Reader,
};
use chromeos_ash_s13::kcer::{
    CertDer, Error, GenerateKeyCallback, Pkcs11Id, PublicKey, PublicKeySpki, Token,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::{Sha1, SHA1_SIZE};

/// The PKCS#11 constants that this file uses. The values are those of
/// `chromeos/constants/pkcs11_definitions.h`, which is in the source tree.
pub mod pkcs11 {
    /// `PKCS11_CKO_CERTIFICATE`.
    pub const CKO_CERTIFICATE: u32 = 0x0000_0001;
    /// `PKCS11_CKO_PUBLIC_KEY`.
    pub const CKO_PUBLIC_KEY: u32 = 0x0000_0002;
    /// `PKCS11_CKO_PRIVATE_KEY`.
    pub const CKO_PRIVATE_KEY: u32 = 0x0000_0003;
    /// `PKCS11_CKK_RSA`.
    pub const CKK_RSA: u32 = 0x0000_0000;
    /// `PKCS11_CKK_EC`.
    pub const CKK_EC: u32 = 0x0000_0003;
    /// `PKCS11_CKC_X_509`.
    pub const CKC_X_509: u32 = 0x0000_0000;
    /// `PKCS11_CK_TRUE`, a `CK_BBOOL`, which is one byte.
    pub const CK_TRUE: u8 = 1;
    /// `PKCS11_CK_FALSE`, a `CK_BBOOL`, which is one byte.
    pub const CK_FALSE: u8 = 0;
    /// `PKCS11_CKR_OK`.
    pub const CKR_OK: u32 = 0x0000_0000;
    /// `PKCS11_CKR_GENERAL_ERROR`.
    pub const CKR_GENERAL_ERROR: u32 = 0x0000_0005;
    /// `PKCS11_CKR_SESSION_HANDLE_INVALID`.
    pub const CKR_SESSION_HANDLE_INVALID: u32 = 0x0000_00B3;
    /// `PKCS11_CKR_SESSION_CLOSED`.
    pub const CKR_SESSION_CLOSED: u32 = 0x0000_00B0;
    /// `PKCS11_CKA_CLASS`.
    pub const CKA_CLASS: u32 = 0x0000_0000;
    /// `PKCS11_CKA_TOKEN`.
    pub const CKA_TOKEN: u32 = 0x0000_0001;
    /// `PKCS11_CKA_PRIVATE`.
    pub const CKA_PRIVATE: u32 = 0x0000_0002;
    /// `PKCS11_CKA_LABEL`.
    pub const CKA_LABEL: u32 = 0x0000_0003;
    /// `PKCS11_CKA_VALUE`.
    pub const CKA_VALUE: u32 = 0x0000_0011;
    /// `PKCS11_CKA_KEY_TYPE`.
    pub const CKA_KEY_TYPE: u32 = 0x0000_0100;
    /// `PKCS11_CKA_SUBJECT`.
    pub const CKA_SUBJECT: u32 = 0x0000_0101;
    /// `PKCS11_CKA_ID`.
    pub const CKA_ID: u32 = 0x0000_0102;
    /// `PKCS11_CKA_SENSITIVE`.
    pub const CKA_SENSITIVE: u32 = 0x0000_0103;
    /// `PKCS11_CKA_ENCRYPT`.
    pub const CKA_ENCRYPT: u32 = 0x0000_0104;
    /// `PKCS11_CKA_DECRYPT`.
    pub const CKA_DECRYPT: u32 = 0x0000_0105;
    /// `PKCS11_CKA_WRAP`.
    pub const CKA_WRAP: u32 = 0x0000_0106;
    /// `PKCS11_CKA_UNWRAP`.
    pub const CKA_UNWRAP: u32 = 0x0000_0107;
    /// `PKCS11_CKA_SIGN`.
    pub const CKA_SIGN: u32 = 0x0000_0108;
    /// `PKCS11_CKA_SIGN_RECOVER`.
    pub const CKA_SIGN_RECOVER: u32 = 0x0000_0109;
    /// `PKCS11_CKA_VERIFY`.
    pub const CKA_VERIFY: u32 = 0x0000_010A;
    /// `PKCS11_CKA_DERIVE`.
    pub const CKA_DERIVE: u32 = 0x0000_010C;
    /// `PKCS11_CKA_MODULUS`.
    pub const CKA_MODULUS: u32 = 0x0000_0120;
    /// `PKCS11_CKA_PUBLIC_EXPONENT`.
    pub const CKA_PUBLIC_EXPONENT: u32 = 0x0000_0122;
    /// `PKCS11_CKA_PRIVATE_EXPONENT`.
    pub const CKA_PRIVATE_EXPONENT: u32 = 0x0000_0123;
    /// `PKCS11_CKA_PRIME_1`.
    pub const CKA_PRIME_1: u32 = 0x0000_0124;
    /// `PKCS11_CKA_PRIME_2`.
    pub const CKA_PRIME_2: u32 = 0x0000_0125;
    /// `PKCS11_CKA_EXPONENT_1`.
    pub const CKA_EXPONENT_1: u32 = 0x0000_0126;
    /// `PKCS11_CKA_EXPONENT_2`.
    pub const CKA_EXPONENT_2: u32 = 0x0000_0127;
    /// `PKCS11_CKA_COEFFICIENT`.
    pub const CKA_COEFFICIENT: u32 = 0x0000_0128;
    /// `PKCS11_CKA_EC_PARAMS`.
    pub const CKA_EC_PARAMS: u32 = 0x0000_0180;
    /// `PKCS11_CKA_EC_POINT`.
    pub const CKA_EC_POINT: u32 = 0x0000_0181;
    /// `PKCS11_CKA_ISSUER`.
    pub const CKA_ISSUER: u32 = 0x0000_0081;
    /// `PKCS11_CKA_SERIAL_NUMBER`.
    pub const CKA_SERIAL_NUMBER: u32 = 0x0000_0082;
    /// `PKCS11_CKA_CERTIFICATE_TYPE`.
    pub const CKA_CERTIFICATE_TYPE: u32 = 0x0000_0080;
    /// `PKCS11_CKA_EXTRACTABLE`.
    pub const CKA_EXTRACTABLE: u32 = 0x0000_0162;
}

/// `chaps::kForceSoftwareAttribute` is `CKA_VENDOR_DEFINED + 4`, as in
/// `chaps_util_impl.cc`. The value of `CKA_VENDOR_DEFINED` is not in the source
/// tree. It is the PKCS#11 value `0x80000000`, and it was not compared.
pub const FORCE_SOFTWARE_ATTRIBUTE: u32 = 0x8000_0000 + 4;

/// `MakeSpan` of a `uint32_t`: its bytes, in native order.
fn u32_span(value: u32) -> [u8; 4] {
    // `MakeSpan` copies the object's bytes, which are native-endian.
    value.to_ne_bytes()
}

/// A `chaps::AttributeList` entry: a type and its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    /// The `chaps::Attribute` type, `PKCS11_CK_ATTRIBUTE_TYPE`.
    pub attr_type: u32,
    /// The value. `set_value` and `set_length` both get these bytes.
    pub value: Vec<u8>,
}

/// `chaps::AttributeList`.
pub type AttributeList = Vec<Attribute>;

/// `kcer::internal::AddAttribute` (in `high_level_chaps_client.cc`): appends an
/// attribute of `attr_type` with the bytes `data`.
pub fn add_attribute(attr_list: &mut AttributeList, attr_type: u32, data: &[u8]) {
    attr_list.push(Attribute {
        attr_type,
        value: data.to_vec(),
    });
}

/// `SessionChapsClient::SlotId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SlotId(pub u64);

/// `SessionChapsClient::ObjectHandle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectHandle(pub u64);

/// `SessionChapsClient::IsSessionError`: the session was closed or is invalid.
pub fn is_session_error(result_code: u32) -> bool {
    result_code == pkcs11::CKR_SESSION_HANDLE_INVALID || result_code == pkcs11::CKR_SESSION_CLOSED
}

/// The part of `kcer::internal::HighLevelChapsClient` that [`KcerTokenUtils`]
/// calls. Its callbacks take the result code of Chaps, as in C++.
pub trait HighLevelChapsClient {
    /// `FindObjects`.
    fn find_objects(
        &self,
        slot_id: SlotId,
        attributes: &AttributeList,
        callback: Box<dyn FnOnce(Vec<ObjectHandle>, u32)>,
    );

    /// `CreateObject`.
    fn create_object(
        &self,
        slot_id: SlotId,
        attributes: &AttributeList,
        callback: Box<dyn FnOnce(ObjectHandle, u32)>,
    );

    /// `DestroyObjectsWithRetries`.
    fn destroy_objects_with_retries(
        &self,
        slot_id: SlotId,
        object_handles: Vec<ObjectHandle>,
        callback: Box<dyn FnOnce(u32)>,
    );
}

/// The RSA numbers of a private key, as `RSA_get0_*` returns them. `None` is a
/// null `BIGNUM`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RsaBignums {
    /// `RSA_get0_n`: the modulus.
    pub n: Option<Vec<u8>>,
    /// `RSA_get0_e`: the public exponent.
    pub e: Option<Vec<u8>>,
    /// `RSA_get0_d`: the private exponent.
    pub d: Option<Vec<u8>>,
    /// `RSA_get0_p`: the first prime factor.
    pub p: Option<Vec<u8>>,
    /// `RSA_get0_q`: the second prime factor.
    pub q: Option<Vec<u8>>,
    /// `RSA_get0_dmp1`.
    pub dmp1: Option<Vec<u8>>,
    /// `RSA_get0_dmq1`.
    pub dmq1: Option<Vec<u8>>,
    /// `RSA_get0_iqmp`.
    pub iqmp: Option<Vec<u8>>,
}

/// The BoringSSL operations that [`KcerTokenUtils`] needs on top of
/// [`Pkcs12Library`]. The C++ code calls these functions directly.
pub trait KeyLibrary: Pkcs12Library + 'static
where
    Self::PKey: 'static,
    Self::X509: 'static,
{
    /// `EVP_PKEY_get1_RSA` followed by the `RSA_get0_*` getters. `None` when
    /// the key is not an RSA key.
    fn rsa_bignums(&self, key: &Self::PKey) -> Option<RsaBignums>;

    /// `crypto::keypair::PublicKey::FromRsaPublicKeyComponents` and
    /// `crypto::evp::PublicKeyToBytes`: the SubjectPublicKeyInfo of an RSA key.
    /// `None` when the key cannot be made.
    fn rsa_spki(&self, modulus: &[u8], exponent: &[u8]) -> Option<Vec<u8>>;

    /// `crypto::keypair::PublicKey::FromEcP256Point` and
    /// `crypto::evp::PublicKeyToBytes`: the SubjectPublicKeyInfo of a P-256
    /// point. `None` when the point cannot be made.
    fn ec_p256_spki(&self, ec_point: &[u8]) -> Option<Vec<u8>>;
}

/// `kcer::internal::MakeRsaSpki`. Empty when the key cannot be made.
pub fn make_rsa_spki<L: KeyLibrary + ?Sized>(
    library: &L,
    modulus: &[u8],
    exponent: &[u8],
) -> PublicKeySpki {
    PublicKeySpki(library.rsa_spki(modulus, exponent).unwrap_or_default())
}

/// `kcer::internal::MakeEcSpki`. Empty when the point cannot be made.
pub fn make_ec_spki<L: KeyLibrary + ?Sized>(library: &L, ec_point: &[u8]) -> PublicKeySpki {
    PublicKeySpki(library.ec_p256_spki(ec_point).unwrap_or_default())
}

/// `kcer::internal::MakePkcs11Id`: the PKCS#11 id of a public key. A key of at
/// most `SHA1_SIZE` bytes is its own id, and a longer key gives its SHA-1.
pub fn make_pkcs11_id(primitives: &dyn ObsoletePrimitives, public_key_data: &[u8]) -> Pkcs11Id {
    if public_key_data.len() <= SHA1_SIZE {
        return Pkcs11Id(public_key_data.to_vec());
    }
    Pkcs11Id(Sha1::hash(primitives, public_key_data).to_vec())
}

/// `kcer::internal::MakeRsaPublicKey`.
pub fn make_rsa_public_key<L: KeyLibrary + ?Sized>(
    library: &L,
    token: Token,
    modulus: &[u8],
    public_exponent: &[u8],
) -> Result<PublicKey, Error> {
    if modulus.is_empty() || public_exponent.is_empty() {
        return Err(Error::FailedToReadAttribute);
    }

    let spki = make_rsa_spki(library, modulus, public_exponent);
    if spki.value().is_empty() {
        return Err(Error::FailedToCreateSpki);
    }

    let pkcs11_id = make_pkcs11_id(library.obsolete_primitives(), modulus);
    if pkcs11_id.value().is_empty() {
        return Err(Error::FailedToGetPkcs11Id);
    }

    Ok(PublicKey::new(token, pkcs11_id, spki))
}

/// `kcer::internal::MakeEcPublicKey`.
pub fn make_ec_public_key<L: KeyLibrary + ?Sized>(
    library: &L,
    token: Token,
    ec_point: &[u8],
) -> Result<PublicKey, Error> {
    if ec_point.is_empty() {
        return Err(Error::FailedToReadAttribute);
    }

    let spki = make_ec_spki(library, ec_point);
    if spki.value().is_empty() {
        return Err(Error::FailedToCreateSpki);
    }

    let pkcs11_id = make_pkcs11_id(library.obsolete_primitives(), ec_point);
    if pkcs11_id.value().is_empty() {
        return Err(Error::FailedToGetPkcs11Id);
    }

    Ok(PublicKey::new(token, pkcs11_id, spki))
}

/// `KcerTokenUtils::ImportKeyTask`: a key that is waiting to be imported, with
/// the attempts left for it.
pub struct ImportKeyTask<K> {
    /// `key_data`.
    pub key_data: KeyData<K>,
    /// `hardware_backed`.
    pub hardware_backed: bool,
    /// `mark_as_migrated`.
    pub mark_as_migrated: bool,
    /// `callback`.
    pub callback: GenerateKeyCallback,
    /// `attemps_left` in C++ (the typo is in the original).
    pub attempts_left: i32,
}

impl<K> ImportKeyTask<K> {
    /// The constructor. Five attempts are allowed.
    pub fn new(
        key_data: KeyData<K>,
        hardware_backed: bool,
        mark_as_migrated: bool,
        callback: GenerateKeyCallback,
    ) -> Self {
        ImportKeyTask {
            key_data,
            hardware_backed,
            mark_as_migrated,
            callback,
            attempts_left: 5,
        }
    }
}

/// The callback of [`KcerTokenUtils::import_pkcs12`]: `did_modify` and the
/// result.
pub type ImportPkcs12Callback = Box<dyn FnOnce(bool, Result<(), Error>)>;

/// `KcerTokenUtils::ImportAllCertsTask`. The certificates are shared with
/// [`Rc`], so that a request can use one while the task moves into a callback.
pub struct ImportAllCertsTask<X> {
    /// `pkcs11_id`.
    pub pkcs11_id: Pkcs11Id,
    /// `certs_data`.
    pub certs_data: Rc<Vec<CertData<X>>>,
    /// `hardware_backed`.
    pub hardware_backed: bool,
    /// `mark_as_migrated`.
    pub mark_as_migrated: bool,
    /// `callback`.
    pub callback: ImportPkcs12Callback,
    /// `attemps_left` in C++.
    pub attempts_left: i32,
}

impl<X> ImportAllCertsTask<X> {
    /// The constructor. Five attempts are allowed.
    pub fn new(
        pkcs11_id: Pkcs11Id,
        certs_data: Vec<CertData<X>>,
        hardware_backed: bool,
        mark_as_migrated: bool,
        callback: ImportPkcs12Callback,
    ) -> Self {
        ImportAllCertsTask {
            pkcs11_id,
            certs_data: Rc::new(certs_data),
            hardware_backed,
            mark_as_migrated,
            callback,
            attempts_left: 5,
        }
    }
}

/// `kcer::internal::KcerTokenUtils`. Shares code between the token
/// implementations that talk to Chaps directly.
pub struct KcerTokenUtils<L: KeyLibrary, C: HighLevelChapsClient + ?Sized> {
    token: Token,
    /// `pkcs_11_slot_id_`. The default is `0xFFFFFFFF`, as in C++, until
    /// [`KcerTokenUtils::initialize`] runs.
    pkcs_11_slot_id: Cell<SlotId>,
    /// `chaps_client_`. Shared with the other token utils, as the C++ pointer.
    chaps_client: Rc<C>,
    /// The reader that the C++ creates in each function. It has no state.
    reader: Pkcs12Reader<L>,
    /// The attribute type of `kcer::pkcs11_custom_attributes::kCkaChromeOsMigratedFromNss`.
    /// Its header is not in the source tree, so the caller gives the value.
    migrated_from_nss_attribute: u32,
}

impl<L: KeyLibrary, C: HighLevelChapsClient + ?Sized + 'static> KcerTokenUtils<L, C> {
    /// The constructor. The Rc is needed because the callbacks keep a [`Weak`]
    /// to the object. `migrated_from_nss_attribute` is the attribute type of
    /// `CKA_CHROMEOS_MIGRATED_FROM_NSS`.
    pub fn new(
        token: Token,
        chaps_client: Rc<C>,
        library: L,
        migrated_from_nss_attribute: u32,
    ) -> Rc<Self> {
        Rc::new(KcerTokenUtils {
            token,
            pkcs_11_slot_id: Cell::new(SlotId(0xFFFF_FFFF)),
            chaps_client,
            reader: Pkcs12Reader::new(library),
            migrated_from_nss_attribute,
        })
    }

    /// `Initialize`. Must be called before any other method.
    pub fn initialize(&self, pkcs_11_slot_id: SlotId) {
        self.pkcs_11_slot_id.set(pkcs_11_slot_id);
    }

    fn library(&self) -> &L {
        self.reader.library()
    }

    fn slot(&self) -> SlotId {
        self.pkcs_11_slot_id.get()
    }

    /// `FindPrivateKey`: looks for the private key objects with `id`. The
    /// callback gets the handles and the Chaps result code.
    pub fn find_private_key(
        &self,
        id: Pkcs11Id,
        callback: Box<dyn FnOnce(Vec<ObjectHandle>, u32)>,
    ) {
        let private_key_class = pkcs11::CKO_PRIVATE_KEY;
        let mut private_key_attrs = AttributeList::new();
        add_attribute(
            &mut private_key_attrs,
            pkcs11::CKA_CLASS,
            &u32_span(private_key_class),
        );
        add_attribute(&mut private_key_attrs, pkcs11::CKA_ID, id.value());

        self.chaps_client
            .find_objects(self.slot(), &private_key_attrs, callback);
    }

    /// `ImportCert`. Creates a certificate object in Chaps. If `kcer_error` is
    /// set in the callback, the import failed without talking to Chaps.
    /// Otherwise the callback gets the result from Chaps.
    #[allow(clippy::too_many_arguments)]
    pub fn import_cert(
        &self,
        cert: &L::X509,
        pkcs11_id: &Pkcs11Id,
        nickname: &str,
        cert_der: &CertDer,
        is_hardware_backed: bool,
        mark_as_migrated: bool,
        callback: Box<dyn FnOnce(Option<Error>, ObjectHandle, u32)>,
    ) {
        let issuer_name_der = match self.reader.get_issuer_name_der(Some(cert)) {
            Ok(der) => der,
            Err(_) => {
                return callback(
                    Some(Error::FailedToGetIssuerName),
                    ObjectHandle(0),
                    pkcs11::CKR_GENERAL_ERROR,
                );
            }
        };

        let subject_name_der = match self.reader.get_subject_name_der(Some(cert)) {
            Ok(der) => der,
            Err(_) => {
                return callback(
                    Some(Error::FailedToGetSubjectName),
                    ObjectHandle(0),
                    pkcs11::CKR_GENERAL_ERROR,
                );
            }
        };

        let serial_number_der = match self.reader.get_serial_number_der(Some(cert)) {
            Ok(der) => der,
            Err(_) => {
                return callback(
                    Some(Error::FailedToGetSerialNumber),
                    ObjectHandle(0),
                    pkcs11::CKR_GENERAL_ERROR,
                );
            }
        };

        if issuer_name_der.is_empty() || subject_name_der.is_empty() || serial_number_der.is_empty()
        {
            return callback(
                Some(Error::InvalidCertificate),
                ObjectHandle(0),
                pkcs11::CKR_GENERAL_ERROR,
            );
        }

        let cert_class = pkcs11::CKO_CERTIFICATE;
        let cert_type = pkcs11::CKC_X_509;
        let k_true = [pkcs11::CK_TRUE];

        let mut cert_attrs = AttributeList::new();
        add_attribute(&mut cert_attrs, pkcs11::CKA_CLASS, &u32_span(cert_class));
        add_attribute(
            &mut cert_attrs,
            pkcs11::CKA_CERTIFICATE_TYPE,
            &u32_span(cert_type),
        );
        add_attribute(&mut cert_attrs, pkcs11::CKA_TOKEN, &k_true);
        add_attribute(&mut cert_attrs, pkcs11::CKA_ID, pkcs11_id.value());
        add_attribute(&mut cert_attrs, pkcs11::CKA_LABEL, nickname.as_bytes());
        add_attribute(&mut cert_attrs, pkcs11::CKA_VALUE, cert_der.value());
        add_attribute(&mut cert_attrs, pkcs11::CKA_ISSUER, &issuer_name_der);
        add_attribute(&mut cert_attrs, pkcs11::CKA_SUBJECT, &subject_name_der);
        add_attribute(
            &mut cert_attrs,
            pkcs11::CKA_SERIAL_NUMBER,
            &serial_number_der,
        );
        if !is_hardware_backed {
            add_attribute(&mut cert_attrs, FORCE_SOFTWARE_ATTRIBUTE, &k_true);
        }
        if mark_as_migrated {
            add_attribute(&mut cert_attrs, self.migrated_from_nss_attribute, &k_true);
        }

        self.chaps_client.create_object(
            self.slot(),
            &cert_attrs,
            Box::new(move |handle, result_code| callback(None, handle, result_code)),
        );
    }

    /// `ImportKey`. Imports an RSA or EC key into Chaps as a pair of public and
    /// private objects. Skips the import when the key already exists.
    pub fn import_key(self: &Rc<Self>, mut task: ImportKeyTask<L::PKey>) {
        task.attempts_left -= 1;
        if task.attempts_left < 0 {
            return (task.callback)(Err(Error::Pkcs11SessionFailure));
        }

        let key = task.key_data.key.as_ref().map(|key| key as &dyn PKey);
        if is_key_rsa_type(key) {
            self.import_rsa_key(task);
        } else if is_key_ec_type(key) {
            self.import_ec_key(task);
        } else {
            (task.callback)(Err(Error::NotSupported));
        }
    }

    fn import_rsa_key(self: &Rc<Self>, task: ImportKeyTask<L::PKey>) {
        let Some(rsa) = task
            .key_data
            .key
            .as_ref()
            .and_then(|key| self.library().rsa_bignums(key))
        else {
            return (task.callback)(Err(Error::FailedToParseKey));
        };

        let public_modulus_bytes = bignum_to_bytes(rsa.n.as_deref());
        let public_exponent_bytes = bignum_to_bytes(rsa.e.as_deref());

        let kcer_public_key = match make_rsa_public_key(
            self.library(),
            self.token,
            &public_modulus_bytes,
            &public_exponent_bytes,
        ) {
            Ok(key) => key,
            Err(error) => return (task.callback)(Err(error)),
        };

        let key_id = kcer_public_key.get_pkcs11_id().clone();
        let weak = Rc::downgrade(self);
        self.find_private_key(
            key_id,
            Box::new(move |handles, result_code| {
                if let Some(this) = weak.upgrade() {
                    this.import_rsa_key_with_existing_key(
                        task,
                        kcer_public_key,
                        handles,
                        result_code,
                    );
                }
            }),
        );
    }

    /// Creates a private key object in Chaps.
    fn import_rsa_key_with_existing_key(
        self: &Rc<Self>,
        task: ImportKeyTask<L::PKey>,
        kcer_public_key: PublicKey,
        handles: Vec<ObjectHandle>,
        result_code: u32,
    ) {
        if is_session_error(result_code) {
            return self.import_key(task);
        }
        if result_code != pkcs11::CKR_OK {
            return (task.callback)(Err(Error::FailedToSearchForObjects));
        }

        // The key was already found in Chaps and will not be imported again.
        // Return success.
        if !handles.is_empty() {
            return (task.callback)(Ok(kcer_public_key));
        }

        let Some(rsa) = task
            .key_data
            .key
            .as_ref()
            .and_then(|key| self.library().rsa_bignums(key))
        else {
            return (task.callback)(Err(Error::FailedToParseKey));
        };

        let public_modulus_bytes = bignum_to_bytes(rsa.n.as_deref());
        let public_exponent_bytes = bignum_to_bytes(rsa.e.as_deref());
        let private_exponent_bytes = bignum_to_bytes(rsa.d.as_deref());
        let prime_factor_1 = bignum_to_bytes(rsa.p.as_deref());
        let prime_factor_2 = bignum_to_bytes(rsa.q.as_deref());
        let exponent_1 = bignum_to_bytes(rsa.dmp1.as_deref());
        let exponent_2 = bignum_to_bytes(rsa.dmq1.as_deref());
        let coefficient = bignum_to_bytes(rsa.iqmp.as_deref());

        if public_modulus_bytes.is_empty()
            || public_exponent_bytes.is_empty()
            || private_exponent_bytes.is_empty()
            || prime_factor_1.is_empty()
            || prime_factor_2.is_empty()
            || exponent_1.is_empty()
            || exponent_2.is_empty()
            || coefficient.is_empty()
        {
            return (task.callback)(Err(Error::FailedToParseKey));
        }

        let k_true = [pkcs11::CK_TRUE];
        let is_software_backed = if task.hardware_backed {
            [pkcs11::CK_FALSE]
        } else {
            [pkcs11::CK_TRUE]
        };
        let mut attrs = AttributeList::new();
        add_attribute(
            &mut attrs,
            pkcs11::CKA_CLASS,
            &u32_span(pkcs11::CKO_PRIVATE_KEY),
        );
        add_attribute(&mut attrs, pkcs11::CKA_KEY_TYPE, &u32_span(pkcs11::CKK_RSA));
        add_attribute(&mut attrs, pkcs11::CKA_TOKEN, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_SENSITIVE, &k_true);
        if !task.hardware_backed {
            add_attribute(&mut attrs, FORCE_SOFTWARE_ATTRIBUTE, &is_software_backed);
        }
        add_attribute(&mut attrs, pkcs11::CKA_EXTRACTABLE, &is_software_backed);
        add_attribute(&mut attrs, pkcs11::CKA_PRIVATE, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_UNWRAP, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_DECRYPT, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_SIGN, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_SIGN_RECOVER, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_MODULUS, &public_modulus_bytes);
        add_attribute(
            &mut attrs,
            pkcs11::CKA_ID,
            kcer_public_key.get_pkcs11_id().value(),
        );
        add_attribute(
            &mut attrs,
            pkcs11::CKA_PUBLIC_EXPONENT,
            &public_exponent_bytes,
        );
        add_attribute(
            &mut attrs,
            pkcs11::CKA_PRIVATE_EXPONENT,
            &private_exponent_bytes,
        );
        add_attribute(&mut attrs, pkcs11::CKA_PRIME_1, &prime_factor_1);
        add_attribute(&mut attrs, pkcs11::CKA_PRIME_2, &prime_factor_2);
        add_attribute(&mut attrs, pkcs11::CKA_EXPONENT_1, &exponent_1);
        add_attribute(&mut attrs, pkcs11::CKA_EXPONENT_2, &exponent_2);
        add_attribute(&mut attrs, pkcs11::CKA_COEFFICIENT, &coefficient);
        if task.mark_as_migrated {
            add_attribute(&mut attrs, self.migrated_from_nss_attribute, &k_true);
        }

        let weak = Rc::downgrade(self);
        self.chaps_client.create_object(
            self.slot(),
            &attrs,
            Box::new(move |priv_key_handle, result_code| {
                if let Some(this) = weak.upgrade() {
                    this.did_import_rsa_private_key(
                        task,
                        kcer_public_key,
                        public_modulus_bytes,
                        public_exponent_bytes,
                        priv_key_handle,
                        result_code,
                    );
                }
            }),
        );
    }

    /// Creates a corresponding public key object in Chaps.
    fn did_import_rsa_private_key(
        self: &Rc<Self>,
        task: ImportKeyTask<L::PKey>,
        kcer_public_key: PublicKey,
        public_modulus_bytes: Vec<u8>,
        public_exponent_bytes: Vec<u8>,
        priv_key_handle: ObjectHandle,
        result_code: u32,
    ) {
        if is_session_error(result_code) {
            return self.import_key(task);
        }
        if result_code != pkcs11::CKR_OK {
            return (task.callback)(Err(Error::FailedToImportKey));
        }

        let k_true = [pkcs11::CK_TRUE];
        let mut attrs = AttributeList::new();
        add_attribute(
            &mut attrs,
            pkcs11::CKA_CLASS,
            &u32_span(pkcs11::CKO_PUBLIC_KEY),
        );
        add_attribute(&mut attrs, pkcs11::CKA_KEY_TYPE, &u32_span(pkcs11::CKK_RSA));
        add_attribute(&mut attrs, pkcs11::CKA_TOKEN, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_WRAP, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_ENCRYPT, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_VERIFY, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_MODULUS, &public_modulus_bytes);
        add_attribute(
            &mut attrs,
            pkcs11::CKA_ID,
            kcer_public_key.get_pkcs11_id().value(),
        );
        add_attribute(
            &mut attrs,
            pkcs11::CKA_PUBLIC_EXPONENT,
            &public_exponent_bytes,
        );
        if !task.hardware_backed {
            add_attribute(&mut attrs, FORCE_SOFTWARE_ATTRIBUTE, &k_true);
        }
        if task.mark_as_migrated {
            add_attribute(&mut attrs, self.migrated_from_nss_attribute, &k_true);
        }

        let weak = Rc::downgrade(self);
        self.chaps_client.create_object(
            self.slot(),
            &attrs,
            Box::new(move |pub_key_handle, result_code| {
                if let Some(this) = weak.upgrade() {
                    this.did_import_key(
                        task,
                        kcer_public_key,
                        priv_key_handle,
                        pub_key_handle,
                        result_code,
                    );
                }
            }),
        );
    }

    fn import_ec_key(self: &Rc<Self>, task: ImportKeyTask<L::PKey>) {
        let ec_point_oct = task
            .key_data
            .key
            .as_ref()
            .and_then(|key| self.library().ec_key(key))
            .map(|ec_key| get_ec_public_key_bytes(Some(ec_key)));
        let Some(ec_point_oct) = ec_point_oct else {
            return (task.callback)(Err(Error::FailedToParseKey));
        };

        let kcer_public_key = match make_ec_public_key(self.library(), self.token, &ec_point_oct) {
            Ok(key) => key,
            Err(error) => return (task.callback)(Err(error)),
        };

        let key_id = kcer_public_key.get_pkcs11_id().clone();
        let weak = Rc::downgrade(self);
        self.find_private_key(
            key_id,
            Box::new(move |handles, result_code| {
                if let Some(this) = weak.upgrade() {
                    this.import_ec_key_with_existing_key(
                        task,
                        kcer_public_key,
                        ec_point_oct,
                        handles,
                        result_code,
                    );
                }
            }),
        );
    }

    fn import_ec_key_with_existing_key(
        self: &Rc<Self>,
        task: ImportKeyTask<L::PKey>,
        kcer_public_key: PublicKey,
        ec_point_oct: Vec<u8>,
        handles: Vec<ObjectHandle>,
        result_code: u32,
    ) {
        if is_session_error(result_code) {
            return self.import_key(task);
        }
        if result_code != pkcs11::CKR_OK {
            return (task.callback)(Err(Error::FailedToSearchForObjects));
        }

        if !handles.is_empty() {
            return (task.callback)(Ok(kcer_public_key));
        }

        let ec_point_der = der_encode_asn1_octet_string(&ec_point_oct);
        let key_parts = task
            .key_data
            .key
            .as_ref()
            .and_then(|key| self.library().ec_key(key))
            .map(|ec_key| {
                (
                    get_ec_private_key_bytes(Some(ec_key)),
                    get_ec_params_der(Some(ec_key)),
                )
            });
        let Some((priv_key_bytes, ec_params_der)) = key_parts else {
            return (task.callback)(Err(Error::FailedToParseKey));
        };
        if priv_key_bytes.is_empty() || ec_params_der.is_empty() || ec_point_der.is_empty() {
            return (task.callback)(Err(Error::FailedToParseKey));
        }

        let k_true = [pkcs11::CK_TRUE];
        let is_software_backed = if task.hardware_backed {
            [pkcs11::CK_FALSE]
        } else {
            [pkcs11::CK_TRUE]
        };
        let mut attrs = AttributeList::new();
        add_attribute(
            &mut attrs,
            pkcs11::CKA_CLASS,
            &u32_span(pkcs11::CKO_PRIVATE_KEY),
        );
        add_attribute(&mut attrs, pkcs11::CKA_KEY_TYPE, &u32_span(pkcs11::CKK_EC));
        add_attribute(&mut attrs, pkcs11::CKA_TOKEN, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_SENSITIVE, &k_true);
        if !task.hardware_backed {
            add_attribute(&mut attrs, FORCE_SOFTWARE_ATTRIBUTE, &is_software_backed);
        }
        add_attribute(&mut attrs, pkcs11::CKA_EXTRACTABLE, &is_software_backed);
        add_attribute(&mut attrs, pkcs11::CKA_SIGN, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_SIGN_RECOVER, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_DERIVE, &k_true);
        add_attribute(
            &mut attrs,
            pkcs11::CKA_ID,
            kcer_public_key.get_pkcs11_id().value(),
        );
        add_attribute(&mut attrs, pkcs11::CKA_VALUE, &priv_key_bytes);
        add_attribute(&mut attrs, pkcs11::CKA_EC_POINT, &ec_point_der);
        add_attribute(&mut attrs, pkcs11::CKA_PRIVATE, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_EC_PARAMS, &ec_params_der);
        if task.mark_as_migrated {
            add_attribute(&mut attrs, self.migrated_from_nss_attribute, &k_true);
        }

        let weak = Rc::downgrade(self);
        self.chaps_client.create_object(
            self.slot(),
            &attrs,
            Box::new(move |priv_key_handle, result_code| {
                if let Some(this) = weak.upgrade() {
                    this.did_import_ec_private_key(
                        task,
                        kcer_public_key,
                        ec_point_der,
                        ec_params_der,
                        priv_key_handle,
                        result_code,
                    );
                }
            }),
        );
    }

    /// Creates the public key object of an EC key in Chaps.
    fn did_import_ec_private_key(
        self: &Rc<Self>,
        task: ImportKeyTask<L::PKey>,
        kcer_public_key: PublicKey,
        ec_point_der: Vec<u8>,
        ec_params_der: Vec<u8>,
        priv_key_handle: ObjectHandle,
        result_code: u32,
    ) {
        if is_session_error(result_code) {
            return self.import_key(task);
        }
        if result_code != pkcs11::CKR_OK {
            return (task.callback)(Err(Error::FailedToImportKey));
        }

        let k_true = [pkcs11::CK_TRUE];
        let mut attrs = AttributeList::new();
        add_attribute(
            &mut attrs,
            pkcs11::CKA_CLASS,
            &u32_span(pkcs11::CKO_PUBLIC_KEY),
        );
        add_attribute(&mut attrs, pkcs11::CKA_KEY_TYPE, &u32_span(pkcs11::CKK_EC));
        add_attribute(&mut attrs, pkcs11::CKA_TOKEN, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_VERIFY, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_DERIVE, &k_true);
        add_attribute(&mut attrs, pkcs11::CKA_EC_PARAMS, &ec_params_der);
        add_attribute(&mut attrs, pkcs11::CKA_EC_POINT, &ec_point_der);
        add_attribute(
            &mut attrs,
            pkcs11::CKA_ID,
            kcer_public_key.get_pkcs11_id().value(),
        );
        if !task.hardware_backed {
            add_attribute(&mut attrs, FORCE_SOFTWARE_ATTRIBUTE, &k_true);
        }
        if task.mark_as_migrated {
            add_attribute(&mut attrs, self.migrated_from_nss_attribute, &k_true);
        }

        let weak = Rc::downgrade(self);
        self.chaps_client.create_object(
            self.slot(),
            &attrs,
            Box::new(move |pub_key_handle, result_code| {
                if let Some(this) = weak.upgrade() {
                    this.did_import_key(
                        task,
                        kcer_public_key,
                        priv_key_handle,
                        pub_key_handle,
                        result_code,
                    );
                }
            }),
        );
    }

    /// The last step of an import. On failure the private key object is
    /// destroyed again.
    fn did_import_key(
        self: &Rc<Self>,
        task: ImportKeyTask<L::PKey>,
        kcer_public_key: PublicKey,
        priv_key_handle: ObjectHandle,
        _pub_key_handle: ObjectHandle,
        result_code: u32,
    ) {
        if is_session_error(result_code) {
            return self.import_key(task);
        }
        if result_code != pkcs11::CKR_OK {
            let ImportKeyTask { callback, .. } = task;
            return self.chaps_client.destroy_objects_with_retries(
                self.slot(),
                vec![priv_key_handle],
                bind_error(callback, Error::FailedToImportKey),
            );
        }
        (task.callback)(Ok(kcer_public_key));
    }

    /// `ImportPkcs12`: imports the key, and then the certificates.
    pub fn import_pkcs12(
        self: &Rc<Self>,
        key_data: KeyData<L::PKey>,
        certs_data: Vec<CertData<L::X509>>,
        hardware_backed: bool,
        mark_as_migrated: bool,
        callback: ImportPkcs12Callback,
    ) {
        let key = key_data.key.as_ref().map(|key| key as &dyn PKey);
        if !is_key_rsa_type(key) && !is_key_ec_type(key) {
            // The C++ logs "Unexpected key type" here.
            return callback(false, Err(Error::UnknownKeyType));
        }

        let pkcs11_id = Pkcs11Id(key_data.cka_id_value.clone());
        let weak = Rc::downgrade(self);
        let import_callback: GenerateKeyCallback = Box::new(move |imported_key| {
            if let Some(this) = weak.upgrade() {
                this.import_pkc12_did_import_key(
                    pkcs11_id,
                    certs_data,
                    hardware_backed,
                    mark_as_migrated,
                    callback,
                    imported_key,
                );
            }
        });

        self.import_key(ImportKeyTask::new(
            key_data,
            hardware_backed,
            mark_as_migrated,
            import_callback,
        ));
    }

    fn import_pkc12_did_import_key(
        self: &Rc<Self>,
        pkcs11_id: Pkcs11Id,
        certs_data: Vec<CertData<L::X509>>,
        hardware_backed: bool,
        mark_as_migrated: bool,
        callback: ImportPkcs12Callback,
        imported_key: Result<PublicKey, Error>,
    ) {
        if let Err(error) = imported_key {
            return callback(false, Err(error));
        }

        self.import_all_certs(ImportAllCertsTask::new(
            pkcs11_id,
            certs_data,
            hardware_backed,
            mark_as_migrated,
            callback,
        ));
    }

    /// `ImportAllCerts`.
    fn import_all_certs(self: &Rc<Self>, mut task: ImportAllCertsTask<L::X509>) {
        task.attempts_left -= 1;
        if task.attempts_left < 0 {
            return (task.callback)(false, Err(Error::Pkcs11SessionFailure));
        }

        // The original vector of certs has to stay unchanged in case a retry is
        // required. The indices track which certs still need to be processed in
        // this attempt, and the last one is taken first, as the C++ `back()`.
        let remaining: Vec<usize> = (0..task.certs_data.len()).collect();
        self.import_all_certs_impl(task, remaining, 0);
    }

    fn import_all_certs_impl(
        self: &Rc<Self>,
        task: ImportAllCertsTask<L::X509>,
        mut remaining: Vec<usize>,
        imports_failed: i32,
    ) {
        let Some(index) = remaining.pop() else {
            let result = if imports_failed != 0 {
                Err(Error::FailedToImportCertificate)
            } else {
                Ok(())
            };
            return (task.callback)(true, result);
        };

        // The certificates are shared, so this borrow ends before `task` moves.
        let certs = Rc::clone(&task.certs_data);
        // The index comes from `0..len` of this same vector, so `get` finds it.
        // The else branch is not reached.
        let Some(cur_cert) = certs.get(index) else {
            return self.import_all_certs_impl(task, remaining, imports_failed + 1);
        };

        let pkcs11_id = task.pkcs11_id.clone();
        let hardware_backed = task.hardware_backed;
        let mark_as_migrated = task.mark_as_migrated;
        let weak = Rc::downgrade(self);
        let callback: Box<dyn FnOnce(Option<Error>, ObjectHandle, u32)> =
            Box::new(move |kcer_error, cert_handle, result_code| {
                if let Some(this) = weak.upgrade() {
                    this.import_all_certs_did_import_one_cert(
                        task,
                        remaining,
                        imports_failed,
                        kcer_error,
                        cert_handle,
                        result_code,
                    );
                }
            });

        self.import_cert(
            &cur_cert.x509,
            &pkcs11_id,
            &cur_cert.nickname,
            &cur_cert.cert_der,
            hardware_backed,
            mark_as_migrated,
            callback,
        );
    }

    fn import_all_certs_did_import_one_cert(
        self: &Rc<Self>,
        task: ImportAllCertsTask<L::X509>,
        remaining: Vec<usize>,
        mut imports_failed: i32,
        kcer_error: Option<Error>,
        _cert_handle: ObjectHandle,
        result_code: u32,
    ) {
        if is_session_error(result_code) {
            // Try again from the beginning. If some keys or certs were imported
            // before the session got closed, they will be found and skipped on
            // the next attempt.
            return self.import_all_certs(task);
        }

        if kcer_error.is_some() || result_code != pkcs11::CKR_OK {
            imports_failed += 1;
        }

        self.import_all_certs_impl(task, remaining, imports_failed);
    }
}

/// `Bind` in `kcer_token_utils.cc`: a callback that ignores the Chaps result code
/// and calls `callback` with `error`.
fn bind_error<T: 'static>(
    callback: Box<dyn FnOnce(Result<T, Error>)>,
    error: Error,
) -> Box<dyn FnOnce(u32)> {
    Box::new(move |_result_code| callback(Err(error)))
}
