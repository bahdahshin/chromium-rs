// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `crypto::MakeNssIdFromPublicKey` and the other functions of
//! `crypto/nss_key_util.h` and `crypto/nss_key_util.cc`: key pairs, DER keys
//! and key lookup in NSS.
//!
//! NSS is not ported. The calls are in [`NssKeyLibrary`], which the caller
//! implements, and the logic around them is here.

/// The type of a public key, as `SECKEY_GetPublicKeyType` reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublicKeyType {
    /// `rsaKey`.
    Rsa,
    /// `ecKey`.
    Ec,
    /// `kNssMldsaKey`, which is 12 in the C++ code.
    Mldsa,
    /// Any other type. The value is the raw `KeyType` from NSS.
    Other(i32),
}

/// The `SECOidTag` values that these functions use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecOidTag {
    /// `SEC_OID_ANSIX962_EC_PRIME256V1`, the only curve that
    /// [`generate_ec_key_pair_nss`] accepts.
    AnsiX962EcPrime256v1,
    /// Any other tag. The value is the raw `SECOidTag`.
    Other(i32),
}

/// `PK11RSAGenParams::pe` in `GenerateRSAKeyPairNSS`.
pub const RSA_PUBLIC_EXPONENT: u64 = 65537;

/// `SEC_ASN1_OBJECT_ID`: the DER tag of an object identifier.
const SEC_ASN1_OBJECT_ID: u8 = 0x06;

/// `KU_DIGITAL_SIGNATURE`.
const KU_DIGITAL_SIGNATURE: u32 = 0x80;
/// `KU_KEY_ENCIPHERMENT`.
const KU_KEY_ENCIPHERMENT: u32 = 0x20;
/// `KU_DATA_ENCIPHERMENT`.
const KU_DATA_ENCIPHERMENT: u32 = 0x10;

/// The NSS calls that the functions in this module make.
///
/// Every `Option` return is a null pointer in C++. Each method is one NSS call,
/// except where the doc comment says otherwise.
pub trait NssKeyLibrary {
    /// A `PK11SlotInfo`.
    type Slot;
    /// A `SECKEYPublicKey`.
    type PublicKey;
    /// A `SECKEYPrivateKey`.
    type PrivateKey;
    /// A `SECItem` that the caller owns. Its `Drop` frees it.
    type Item;
    /// A `CERTSubjectPublicKeyInfo`.
    type SubjectPublicKeyInfo;

    /// `EnsureNSSInit()`.
    fn ensure_nss_init(&self);
    /// `SECKEY_GetPublicKeyType`.
    fn public_key_type(&self, key: &Self::PublicKey) -> PublicKeyType;
    /// The `u.rsa.modulus` of an RSA public key.
    fn rsa_modulus(&self, key: &Self::PublicKey) -> Vec<u8>;
    /// The `u.ec.publicValue` of an EC public key.
    fn ec_public_value(&self, key: &Self::PublicKey) -> Vec<u8>;
    /// The `publicValue` of an ML-DSA public key, which is the second field of
    /// `NssSeckeyMldsaPublicKey`.
    fn mldsa_public_value(&self, key: &Self::PublicKey) -> Vec<u8>;
    /// `PK11_MakeIDFromPubKey` on `value`.
    fn make_id_from_pub_key(&self, value: &[u8]) -> Option<Self::Item>;
    /// `SECKEY_DecodeDERSubjectPublicKeyInfo`.
    fn decode_der_subject_public_key_info(
        &self,
        input: &[u8],
    ) -> Option<Self::SubjectPublicKeyInfo>;
    /// `SECKEY_ExtractPublicKey`.
    fn extract_public_key(&self, spki: &Self::SubjectPublicKeyInfo) -> Option<Self::PublicKey>;
    /// `PK11_GenerateKeyPair` with `CKM_RSA_PKCS_KEY_PAIR_GEN` and the
    /// `PK11RSAGenParams` made from `key_size_in_bits` and `public_exponent`.
    /// `permanent` is used for both the token and the sensitive flag. Returns
    /// the public and the private key, or `None` if the private key is null.
    fn generate_rsa_key_pair(
        &self,
        slot: &Self::Slot,
        key_size_in_bits: u16,
        public_exponent: u64,
        permanent: bool,
    ) -> Option<(Self::PublicKey, Self::PrivateKey)>;
    /// `SECOID_FindOIDByTag`: the contents of the OID (`oid.data`), or `None`.
    fn find_oid_by_tag(&self, tag: SecOidTag) -> Option<Vec<u8>>;
    /// `PK11_GenerateKeyPair` with `CKM_EC_KEY_PAIR_GEN`, and the DER
    /// `ec_parameters`. Returns the public and the private key, or `None` if the
    /// private key is null.
    fn generate_ec_key_pair(
        &self,
        slot: &Self::Slot,
        ec_params_der: &[u8],
        permanent: bool,
    ) -> Option<(Self::PublicKey, Self::PrivateKey)>;
    /// `SEC_QuickDERDecodeItem` with `SEC_AnyTemplate`. Returns the contents of
    /// `input` as one DER element, or `None` if `input` is not exactly one
    /// element.
    fn decode_single_der_element(&self, input: &[u8]) -> Option<Vec<u8>>;
    /// `PK11_ImportDERPrivateKeyInfoAndReturnKey` on the DER `private_key_info`.
    /// Returns the key, or `None` if NSS does not import it. The C++ returns a
    /// null key on success too, which is treated here as `None`.
    fn import_der_private_key_info(
        &self,
        slot: &Self::Slot,
        private_key_info: &[u8],
        permanent: bool,
        key_usage: u32,
    ) -> Option<Self::PrivateKey>;
    /// `SECMOD_GetReadLock` on the default module list.
    fn get_module_read_lock(&self);
    /// `SECMOD_ReleaseReadLock` on the default module list.
    fn release_module_read_lock(&self);
    /// The slots of the default module list, one inner list per module, in
    /// list order. A module that is not loaded contributes an empty list. A
    /// loaded module contributes its first `slotCount` slots.
    fn default_module_slots(&self) -> Vec<Vec<&Self::Slot>>;
    /// `PK11_FindKeyByKeyID(slot, cka_id, nullptr)`.
    fn find_key_by_key_id(
        &self,
        slot: &Self::Slot,
        cka_id: &Self::Item,
    ) -> Option<Self::PrivateKey>;
}

/// `AutoSECMODListReadLock`: holds the read lock of the module list until it is
/// dropped.
struct ModuleListReadLock<'a, L: NssKeyLibrary> {
    lib: &'a L,
}

impl<'a, L: NssKeyLibrary> ModuleListReadLock<'a, L> {
    fn new(lib: &'a L) -> Self {
        lib.get_module_read_lock();
        Self { lib }
    }
}

impl<L: NssKeyLibrary> Drop for ModuleListReadLock<'_, L> {
    fn drop(&mut self) {
        self.lib.release_module_read_lock();
    }
}

/// `MakeNssIdFromPublicKey`: the CKA_ID of `public_key`, or `None` on error. Only
/// RSA, EC and ML-DSA keys are supported.
pub fn make_nss_id_from_public_key<L: NssKeyLibrary>(
    lib: &L,
    public_key: &L::PublicKey,
) -> Option<L::Item> {
    match lib.public_key_type(public_key) {
        PublicKeyType::Rsa => lib.make_id_from_pub_key(&lib.rsa_modulus(public_key)),
        PublicKeyType::Ec => lib.make_id_from_pub_key(&lib.ec_public_value(public_key)),
        PublicKeyType::Mldsa => lib.make_id_from_pub_key(&lib.mldsa_public_value(public_key)),
        PublicKeyType::Other(_) => None,
    }
}

/// `MakeNssIdFromSpki`: decodes `input` as a SubjectPublicKeyInfo and returns the
/// CKA_ID of that public key, or `None` on error.
pub fn make_nss_id_from_spki<L: NssKeyLibrary>(lib: &L, input: &[u8]) -> Option<L::Item> {
    let spki = decode_subject_public_key_info_nss(lib, input)?;
    let public_key = lib.extract_public_key(&spki)?;
    make_nss_id_from_public_key(lib, &public_key)
}

/// `GenerateRSAKeyPairNSS`: generates an RSA key pair of `num_bits` in `slot`.
/// If `permanent` is true, the key is permanent and not exportable in plaintext.
/// Returns the public and the private key, or `None` on failure.
pub fn generate_rsa_key_pair_nss<L: NssKeyLibrary>(
    lib: &L,
    slot: &L::Slot,
    num_bits: u16,
    permanent: bool,
) -> Option<(L::PublicKey, L::PrivateKey)> {
    lib.generate_rsa_key_pair(slot, num_bits, RSA_PUBLIC_EXPONENT, permanent)
}

/// `GenerateECKeyPairNSS`: generates an EC key pair on `named_curve` in `slot`.
/// Only `SEC_OID_ANSIX962_EC_PRIME256V1` is supported. If `permanent` is true,
/// the key is permanent and not exportable in plaintext. Returns the public and
/// the private key, or `None` on failure. The C++ LOG(ERROR) messages are not
/// written.
pub fn generate_ec_key_pair_nss<L: NssKeyLibrary>(
    lib: &L,
    slot: &L::Slot,
    named_curve: SecOidTag,
    permanent: bool,
) -> Option<(L::PublicKey, L::PrivateKey)> {
    if named_curve != SecOidTag::AnsiX962EcPrime256v1 {
        return None;
    }
    let oid = lib.find_oid_by_tag(named_curve)?;
    // The DER of the parameters: the OID tag, its length, then the OID.
    let mut ec_params_der = Vec::with_capacity(2 + oid.len());
    ec_params_der.push(SEC_ASN1_OBJECT_ID);
    // The C++ stores the length in an unsigned char, so it is truncated the
    // same way.
    ec_params_der.push(oid.len() as u8);
    ec_params_der.extend_from_slice(&oid);
    lib.generate_ec_key_pair(slot, &ec_params_der, permanent)
}

/// `ImportNSSKeyFromPrivateKeyInfo`: imports the DER PKCS #8 PrivateKeyInfo
/// `input` into `slot`. Returns `None` on error. If `permanent` is true, the key
/// is permanent and not exportable in plaintext.
pub fn import_nss_key_from_private_key_info<L: NssKeyLibrary>(
    lib: &L,
    slot: &L::Slot,
    input: &[u8],
    permanent: bool,
) -> Option<L::PrivateKey> {
    // Excess data is illegal, but NSS silently accepts it, so first make sure
    // that `input` is a single ASN.1 element.
    let der_private_key_info = lib.decode_single_der_element(input)?;
    // Allow the private key to be used for key unwrapping, data decryption, and
    // signature generation.
    let key_usage = KU_KEY_ENCIPHERMENT | KU_DATA_ENCIPHERMENT | KU_DIGITAL_SIGNATURE;
    lib.import_der_private_key_info(slot, &der_private_key_info, permanent, key_usage)
}

/// `FindNSSKeyFromPublicKeyInfo`: decodes `input` as a SubjectPublicKeyInfo and
/// searches every slot of every module for its private key half. Returns the
/// private key, or `None`.
///
/// The CKA_ID of a key pair is derived from the public key. NSS does this, but
/// PKCS#11 does not guarantee it, so keys made outside NSS may not be found.
pub fn find_nss_key_from_public_key_info<L: NssKeyLibrary>(
    lib: &L,
    input: &[u8],
) -> Option<L::PrivateKey> {
    lib.ensure_nss_init();
    let cka_id = make_nss_id_from_spki(lib, input)?;
    // Search all slots in all modules for the key with the given ID.
    let _lock = ModuleListReadLock::new(lib);
    for module_slots in lib.default_module_slots() {
        for slot in module_slots {
            if let Some(key) = lib.find_key_by_key_id(slot, &cka_id) {
                return Some(key);
            }
        }
    }
    // The key was not found in any module.
    None
}

/// `FindNSSKeyFromPublicKeyInfoInSlot`: as [`find_nss_key_from_public_key_info`],
/// but only searches `slot`.
pub fn find_nss_key_from_public_key_info_in_slot<L: NssKeyLibrary>(
    lib: &L,
    input: &[u8],
    slot: &L::Slot,
) -> Option<L::PrivateKey> {
    let cka_id = make_nss_id_from_spki(lib, input)?;
    lib.find_key_by_key_id(slot, &cka_id)
}

/// `DecodeSubjectPublicKeyInfoNSS`: decodes `input` as a DER X.509
/// SubjectPublicKeyInfo.
pub fn decode_subject_public_key_info_nss<L: NssKeyLibrary>(
    lib: &L,
    input: &[u8],
) -> Option<L::SubjectPublicKeyInfo> {
    lib.decode_der_subject_public_key_info(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A fake NSS with one slot. It keeps the keys it makes, with their CKA_IDs,
    /// and can remove them, so that the lookups can be tested.
    #[derive(Default)]
    struct FakeNss {
        keys: RefCell<Vec<StoredKey>>,
        init_calls: Cell<u32>,
        lock_depth: Cell<i32>,
        next_id: Cell<u32>,
        slot: FakeSlot,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct StoredKey {
        id: u32,
        key_type: PublicKeyType,
        modulus_bits: u16,
        public_value: Vec<u8>,
        cka_id: Vec<u8>,
        der_spki: Vec<u8>,
        destroyed: bool,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct FakeSlot;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct FakePublicKey {
        id: u32,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct FakePrivateKey {
        id: u32,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct FakeSpki {
        id: u32,
    }

    impl FakeNss {
        fn new() -> Self {
            Self::default()
        }

        fn internal_slot(&self) -> FakeSlot {
            self.slot
        }

        fn add_key(
            &self,
            key_type: PublicKeyType,
            modulus_bits: u16,
            public_value: Vec<u8>,
            permanent: bool,
        ) -> u32 {
            let id = self.next_id.get() + 1;
            self.next_id.set(id);
            let der_spki = format!("spki-{id}-{permanent}").into_bytes();
            let cka_id = public_value.clone();
            self.keys.borrow_mut().push(StoredKey {
                id,
                key_type,
                modulus_bits,
                public_value,
                cka_id,
                der_spki,
                destroyed: false,
            });
            id
        }

        fn key_with_id(&self, id: u32) -> Option<StoredKey> {
            self.keys
                .borrow()
                .iter()
                .find(|k| k.id == id && !k.destroyed)
                .cloned()
        }

        /// `SECKEY_EncodeDERSubjectPublicKeyInfo`.
        fn encode_spki(&self, key: &FakePublicKey) -> Vec<u8> {
            self.key_with_id(key.id)
                .map(|k| k.der_spki)
                .unwrap_or_default()
        }

        /// `SECKEY_GetPrivateKeyType`.
        fn private_key_type(&self, key: &FakePrivateKey) -> PublicKeyType {
            self.key_with_id(key.id)
                .map(|k| k.key_type)
                .unwrap_or(PublicKeyType::Other(-1))
        }

        /// `PK11_GetPrivateModulusLen`, in bytes.
        fn private_modulus_len(&self, key: &FakePrivateKey) -> usize {
            self.key_with_id(key.id)
                .map(|k| usize::from(k.modulus_bits).div_ceil(8))
                .unwrap_or(0)
        }

        /// `PK11_DestroyTokenObject`.
        fn destroy_token_object(&self, id: u32) {
            for key in self.keys.borrow_mut().iter_mut() {
                if key.id == id {
                    key.destroyed = true;
                }
            }
        }
    }

    impl NssKeyLibrary for FakeNss {
        type Slot = FakeSlot;
        type PublicKey = FakePublicKey;
        type PrivateKey = FakePrivateKey;
        type Item = Vec<u8>;
        type SubjectPublicKeyInfo = FakeSpki;

        fn ensure_nss_init(&self) {
            self.init_calls.set(self.init_calls.get() + 1);
        }

        fn public_key_type(&self, key: &FakePublicKey) -> PublicKeyType {
            self.key_with_id(key.id)
                .map(|k| k.key_type)
                .unwrap_or(PublicKeyType::Other(-1))
        }

        fn rsa_modulus(&self, key: &FakePublicKey) -> Vec<u8> {
            self.key_with_id(key.id)
                .map(|k| k.public_value)
                .unwrap_or_default()
        }

        fn ec_public_value(&self, key: &FakePublicKey) -> Vec<u8> {
            self.key_with_id(key.id)
                .map(|k| k.public_value)
                .unwrap_or_default()
        }

        fn mldsa_public_value(&self, key: &FakePublicKey) -> Vec<u8> {
            self.key_with_id(key.id)
                .map(|k| k.public_value)
                .unwrap_or_default()
        }

        /// The fake's CKA_ID is the public value itself.
        fn make_id_from_pub_key(&self, value: &[u8]) -> Option<Vec<u8>> {
            if value.is_empty() {
                None
            } else {
                Some(value.to_vec())
            }
        }

        fn decode_der_subject_public_key_info(&self, input: &[u8]) -> Option<FakeSpki> {
            self.keys
                .borrow()
                .iter()
                .find(|k| k.der_spki == input && !k.destroyed)
                .map(|k| FakeSpki { id: k.id })
        }

        fn extract_public_key(&self, spki: &FakeSpki) -> Option<FakePublicKey> {
            self.key_with_id(spki.id)
                .map(|_| FakePublicKey { id: spki.id })
        }

        fn generate_rsa_key_pair(
            &self,
            _slot: &FakeSlot,
            key_size_in_bits: u16,
            public_exponent: u64,
            permanent: bool,
        ) -> Option<(FakePublicKey, FakePrivateKey)> {
            if public_exponent != RSA_PUBLIC_EXPONENT {
                return None;
            }
            let modulus = vec![0xa5; usize::from(key_size_in_bits).div_ceil(8)];
            let id = self.add_key(PublicKeyType::Rsa, key_size_in_bits, modulus, permanent);
            Some((FakePublicKey { id }, FakePrivateKey { id }))
        }

        fn find_oid_by_tag(&self, tag: SecOidTag) -> Option<Vec<u8>> {
            match tag {
                SecOidTag::AnsiX962EcPrime256v1 => {
                    Some(vec![0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07])
                }
                SecOidTag::Other(_) => None,
            }
        }

        fn generate_ec_key_pair(
            &self,
            _slot: &FakeSlot,
            ec_params_der: &[u8],
            permanent: bool,
        ) -> Option<(FakePublicKey, FakePrivateKey)> {
            // The fake only knows P-256, whose parameters are the OID.
            if ec_params_der.len() != 10 {
                return None;
            }
            let point = vec![0x04; 65];
            let id = self.add_key(PublicKeyType::Ec, 256, point, permanent);
            Some((FakePublicKey { id }, FakePrivateKey { id }))
        }

        /// The fake checks the outer length byte and that nothing follows it.
        fn decode_single_der_element(&self, input: &[u8]) -> Option<Vec<u8>> {
            let (_tag, rest) = input.split_first()?;
            let (&len_byte, body) = rest.split_first()?;
            let len = if len_byte < 0x80 {
                usize::from(len_byte)
            } else {
                return None;
            };
            if body.len() == len {
                Some(input.to_vec())
            } else {
                None
            }
        }

        fn import_der_private_key_info(
            &self,
            _slot: &FakeSlot,
            private_key_info: &[u8],
            permanent: bool,
            _key_usage: u32,
        ) -> Option<FakePrivateKey> {
            let id = self.add_key(
                PublicKeyType::Other(0),
                0,
                private_key_info.to_vec(),
                permanent,
            );
            Some(FakePrivateKey { id })
        }

        fn get_module_read_lock(&self) {
            self.lock_depth.set(self.lock_depth.get() + 1);
        }

        fn release_module_read_lock(&self) {
            self.lock_depth.set(self.lock_depth.get() - 1);
        }

        fn default_module_slots(&self) -> Vec<Vec<&FakeSlot>> {
            vec![vec![&self.slot]]
        }

        fn find_key_by_key_id(&self, _slot: &FakeSlot, cka_id: &Vec<u8>) -> Option<FakePrivateKey> {
            self.keys
                .borrow()
                .iter()
                .find(|k| k.cka_id == *cka_id && !k.destroyed)
                .map(|k| FakePrivateKey { id: k.id })
        }
    }

    #[test]
    fn generate_rsa_key_pair_nss_1024() {
        let nss = FakeNss::new();
        let slot = nss.internal_slot();
        let key_size_bits = 1024;
        let (public_key, private_key) =
            generate_rsa_key_pair_nss(&nss, &slot, key_size_bits, false)
                .expect("the key pair is generated");
        assert_eq!(nss.public_key_type(&public_key), PublicKeyType::Rsa);
        assert_eq!(nss.private_key_type(&private_key), PublicKeyType::Rsa);
        assert_eq!(
            nss.private_modulus_len(&private_key),
            usize::from(key_size_bits).div_ceil(8)
        );
    }

    #[test]
    fn find_nss_key_from_public_key_info_finds_the_pair() {
        let nss = FakeNss::new();
        let slot = nss.internal_slot();
        // Create an NSS keypair, which will put the keys in the user's NSSDB.
        let (public_key, private_key) =
            generate_rsa_key_pair_nss(&nss, &slot, 512, false).expect("generated");
        let public_key_der = nss.encode_spki(&public_key);
        assert!(!public_key_der.is_empty());

        let private_key2 = find_nss_key_from_public_key_info(&nss, &public_key_der).expect("found");
        assert_eq!(private_key.id, private_key2.id);
        assert!(nss.init_calls.get() >= 1);
        // The module list lock is released when the search ends.
        assert_eq!(nss.lock_depth.get(), 0);
    }

    #[test]
    fn failed_find_nss_key_from_public_key_info() {
        let nss = FakeNss::new();
        let slot = nss.internal_slot();
        // Create an NSS keypair, which will put the keys in the user's NSSDB.
        let (public_key, private_key) =
            generate_rsa_key_pair_nss(&nss, &slot, 512, false).expect("generated");
        let public_key_der = nss.encode_spki(&public_key);
        // Remove the keys from the DB, and make sure we can't find them again.
        nss.destroy_token_object(private_key.id);
        nss.destroy_token_object(public_key.id);
        assert!(find_nss_key_from_public_key_info(&nss, &public_key_der).is_none());
        assert_eq!(nss.lock_depth.get(), 0);
    }

    #[test]
    fn make_nss_id_from_public_key_by_type() {
        let nss = FakeNss::new();
        let rsa = FakePublicKey {
            id: nss.add_key(PublicKeyType::Rsa, 8, vec![1, 2, 3], false),
        };
        assert_eq!(make_nss_id_from_public_key(&nss, &rsa), Some(vec![1, 2, 3]));
        let other = FakePublicKey {
            id: nss.add_key(PublicKeyType::Other(9), 8, vec![4], false),
        };
        assert_eq!(make_nss_id_from_public_key(&nss, &other), None);
    }

    #[test]
    fn make_nss_id_from_spki_rejects_bad_input() {
        let nss = FakeNss::new();
        assert_eq!(make_nss_id_from_spki(&nss, b"unknown"), None);
    }

    #[test]
    fn generate_ec_key_pair_only_accepts_p256() {
        let nss = FakeNss::new();
        let slot = nss.internal_slot();
        assert!(generate_ec_key_pair_nss(&nss, &slot, SecOidTag::Other(1), false).is_none());
        let (public_key, private_key) =
            generate_ec_key_pair_nss(&nss, &slot, SecOidTag::AnsiX962EcPrime256v1, true)
                .expect("generated");
        assert_eq!(nss.public_key_type(&public_key), PublicKeyType::Ec);
        assert_eq!(
            nss.private_key_type(&FakePrivateKey { id: private_key.id }),
            PublicKeyType::Ec
        );
    }

    #[test]
    fn import_private_key_info_needs_one_element() {
        let nss = FakeNss::new();
        let slot = nss.internal_slot();
        // A SEQUENCE of two bytes, with nothing after it.
        assert!(
            import_nss_key_from_private_key_info(&nss, &slot, &[0x30, 0x02, 1, 2], true).is_some()
        );
        // Excess data after the element is refused.
        assert!(
            import_nss_key_from_private_key_info(&nss, &slot, &[0x30, 0x02, 1, 2, 0], true)
                .is_none()
        );
        assert!(import_nss_key_from_private_key_info(&nss, &slot, &[], true).is_none());
    }

    #[test]
    fn find_in_slot_uses_only_that_slot() {
        let nss = FakeNss::new();
        let slot = nss.internal_slot();
        let (public_key, private_key) =
            generate_rsa_key_pair_nss(&nss, &slot, 512, false).expect("generated");
        let der = nss.encode_spki(&public_key);
        let found = find_nss_key_from_public_key_info_in_slot(&nss, &der, &slot);
        assert_eq!(found.map(|k| k.id), Some(private_key.id));
    }

    #[test]
    fn decode_subject_public_key_info_round_trip() {
        let nss = FakeNss::new();
        let slot = nss.internal_slot();
        let (public_key, _) =
            generate_rsa_key_pair_nss(&nss, &slot, 512, false).expect("generated");
        let der = nss.encode_spki(&public_key);
        let spki = decode_subject_public_key_info_nss(&nss, &der).expect("decoded");
        assert_eq!(nss.extract_public_key(&spki), Some(public_key));
        assert!(decode_subject_public_key_info_nss(&nss, b"not a key").is_none());
    }
}
