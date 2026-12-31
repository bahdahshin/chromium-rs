// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/chaps_util/chaps_util_impl.h` and
//! `chaps_util_impl.cc`.
//!
//! [`ChapsUtilImpl`] generates an RSA key pair in software, inside Chaps, and
//! gives the key the NSS key ID of its public key. The NSS calls (the slot, the
//! key lookup and the ID of a public key) are the trait [`NssSlotOps`], which
//! the caller supplies.

use chromeos_ash_s14::chaps_util::ChapsUtil;
use chromeos_ash_s16::pkcs11_definitions::{
    PKCS11_CKA_EXTRACTABLE, PKCS11_CKA_ID, PKCS11_CKA_MODULUS, PKCS11_CKA_MODULUS_BITS,
    PKCS11_CKA_PRIVATE, PKCS11_CKA_PUBLIC_EXPONENT, PKCS11_CKA_SENSITIVE, PKCS11_CKA_SIGN,
    PKCS11_CKA_TOKEN, PKCS11_CKA_VERIFY, PKCS11_CKM_RSA_PKCS_KEY_PAIR_GEN, PKCS11_CKR_OK,
};
use chromeos_ash_s17::chaps_slot_session::{
    ChapsSlotSession, ChapsSlotSessionFactory, CkAttribute, CkMechanism, CkObjectHandle, CkRv,
    CkSlotId,
};

/// `CKR_SESSION_HANDLE_INVALID`.
const CKR_SESSION_HANDLE_INVALID: CkRv = 0x0000_00B3;
/// `CKR_SESSION_CLOSED`.
const CKR_SESSION_CLOSED: CkRv = 0x0000_00B0;

/// `CKA_VENDOR_DEFINED`, the start of the vendor-defined attribute range.
const CKA_VENDOR_DEFINED: u64 = 0x8000_0000;
/// `kForceSoftwareAttribute`: makes Chaps generate the key in software.
const FORCE_SOFTWARE_ATTRIBUTE: u64 = CKA_VENDOR_DEFINED + 4;
/// `kKeyInSoftware`: whether Chaps holds the key in software.
const KEY_IN_SOFTWARE_ATTRIBUTE: u64 = CKA_VENDOR_DEFINED + 5;

/// The number of attempts of `PerformWithRetries`.
const MAX_ATTEMPTS: u32 = 5;

/// The public exponent 65537, as big-endian bytes.
const PUBLIC_EXPONENT: [u8; 3] = [0x01, 0x00, 0x01];

/// The NSS calls of the implementation. `Slot` is `PK11SlotInfo`, and the keys
/// are the NSS key objects.
pub trait NssSlotOps {
    /// `PK11SlotInfo`.
    type Slot: ?Sized;
    /// `SECKEYPublicKey`.
    type PublicKey;
    /// `SECKEYPrivateKey`.
    type PrivateKey;

    /// `crypto::IsSlotProvidedByChaps`.
    fn is_slot_provided_by_chaps(&self, slot: &Self::Slot) -> bool;

    /// `PK11_GetSlotID`.
    fn slot_id(&self, slot: &Self::Slot) -> CkSlotId;

    /// `PK11_MakeIDFromPubKey` on the modulus. `None` is a null item.
    fn make_id_from_pub_key(&self, modulus: &[u8]) -> Option<Vec<u8>>;

    /// `PK11_FindKeyByKeyID`. `None` is a null key.
    fn find_key_by_key_id(&self, slot: &Self::Slot, key_id: &[u8]) -> Option<Self::PrivateKey>;

    /// `SECKEY_ConvertToPublicKey`. `None` is a null key.
    fn convert_to_public_key(&self, private_key: &Self::PrivateKey) -> Option<Self::PublicKey>;
}

/// `ChapsUtilImpl`.
pub struct ChapsUtilImpl<N: NssSlotOps> {
    chaps_slot_session_factory: Box<dyn ChapsSlotSessionFactory>,
    nss: N,
    /// If true, every slot is assumed to be a chaps-provided slot.
    is_chaps_provided_slot_for_testing: bool,
}

impl<N: NssSlotOps> ChapsUtilImpl<N> {
    /// The constructor of the C++ class.
    pub fn new(chaps_slot_session_factory: Box<dyn ChapsSlotSessionFactory>, nss: N) -> Self {
        Self {
            chaps_slot_session_factory,
            nss,
            is_chaps_provided_slot_for_testing: false,
        }
    }

    /// `SetIsChapsProvidedSlotForTesting`. If called with true, every slot is
    /// assumed to be a chaps-provided slot.
    pub fn set_is_chaps_provided_slot_for_testing(&mut self, value: bool) {
        self.is_chaps_provided_slot_for_testing = value;
    }

    /// `GetChapsSlotSessionForSlot`.
    fn get_chaps_slot_session_for_slot(&self, slot: &N::Slot) -> Option<Box<dyn ChapsSlotSession>> {
        if !self.is_chaps_provided_slot_for_testing && !self.nss.is_slot_provided_by_chaps(slot) {
            return None;
        }
        // The C++ comment: ChapsSlotSession(Factory) expects something else to have
        // called C_Initialize, which NSS has done for a chaps-provided slot.
        self.chaps_slot_session_factory
            .create_chaps_slot_session(self.nss.slot_id(slot))
    }
}

impl<N: NssSlotOps> ChapsUtil for ChapsUtilImpl<N> {
    type Slot = N::Slot;
    type PublicKey = N::PublicKey;
    type PrivateKey = N::PrivateKey;

    /// `GenerateSoftwareBackedRSAKey`. The key is generated in Chaps, checked
    /// to be in software, and given the NSS key ID of its public key. The
    /// outputs are set only when the key is found; a failure leaves them as
    /// they were, except that the private key is set once it is found.
    fn generate_software_backed_rsa_key(
        &self,
        slot: &N::Slot,
        num_bits: u16,
        out_public_key: &mut N::PublicKey,
        out_private_key: &mut N::PrivateKey,
    ) -> bool {
        let Some(mut chaps_session) = self.get_chaps_slot_session_for_slot(slot) else {
            return false;
        };
        let session: &mut dyn ChapsSlotSession = chaps_session.as_mut();
        let Some(mut key_pair) = generate_software_backed_rsa_key_pair(session, num_bits) else {
            return false;
        };
        // Safety check that software-backed key generation was triggered.
        if is_key_software_backed(session, key_pair.private_key) != Some(true) {
            return false;
        }
        let Some(cka_id) = create_nss_cka_id(session, &key_pair, &self.nss) else {
            return false;
        };
        if !set_cka_id(session, &mut key_pair, &cka_id) {
            return false;
        }
        let Some(private_key) = self.nss.find_key_by_key_id(slot, &cka_id) else {
            // The C++ logs with LOG(ERROR): "Failed to find private key."
            return false;
        };
        *out_private_key = private_key;
        let Some(public_key) = self.nss.convert_to_public_key(&*out_private_key) else {
            // The C++ logs with LOG(ERROR): "Failed to extract public key."
            return false;
        };
        *out_public_key = public_key;
        true
    }
}

/// The handles of a generated key pair.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct KeyPairHandles {
    public_key: CkObjectHandle,
    private_key: CkObjectHandle,
}

/// `PerformWithRetries`: runs `operation` until it succeeds. A session that
/// was closed or whose handle is invalid is reopened, up to five attempts.
fn perform_with_retries(
    chaps_session: &mut dyn ChapsSlotSession,
    mut operation: impl FnMut(&mut dyn ChapsSlotSession) -> CkRv,
) -> bool {
    for _ in 0..MAX_ATTEMPTS {
        let result = operation(chaps_session);
        if result == PKCS11_CKR_OK {
            return true;
        }
        if result != CKR_SESSION_HANDLE_INVALID && result != CKR_SESSION_CLOSED {
            // The C++ logs with LOG(ERROR).
            return false;
        }
        if !chaps_session.reopen_session() {
            return false;
        }
    }
    // The C++ logs with LOG(ERROR).
    false
}

/// `GenerateSoftwareBackedRSAKeyPair`: generates a key pair of `num_bits` in
/// software. The ID is set later, from the modulus of the public key.
fn generate_software_backed_rsa_key_pair(
    chaps_session: &mut dyn ChapsSlotSession,
    num_bits: u16,
) -> Option<KeyPairHandles> {
    let modulus_bits = u64::from(num_bits);
    let true_value = vec![1u8];
    let false_value = vec![0u8];

    // Public key attributes. CKA_ID is set later, and CKA_LABEL is not set, as
    // NSS does.
    let mut pub_attributes = vec![
        CkAttribute {
            attr_type: u64::from(PKCS11_CKA_TOKEN),
            value: true_value.clone(),
        },
        CkAttribute {
            attr_type: u64::from(PKCS11_CKA_PRIVATE),
            value: false_value.clone(),
        },
        CkAttribute {
            attr_type: u64::from(PKCS11_CKA_VERIFY),
            value: true_value.clone(),
        },
        CkAttribute {
            attr_type: u64::from(PKCS11_CKA_MODULUS_BITS),
            value: modulus_bits.to_le_bytes().to_vec(),
        },
        CkAttribute {
            attr_type: u64::from(PKCS11_CKA_PUBLIC_EXPONENT),
            value: PUBLIC_EXPONENT.to_vec(),
        },
    ];

    // Private key attributes.
    let mut priv_attributes = vec![
        CkAttribute {
            attr_type: u64::from(PKCS11_CKA_TOKEN),
            value: true_value.clone(),
        },
        CkAttribute {
            attr_type: u64::from(PKCS11_CKA_PRIVATE),
            value: true_value.clone(),
        },
        CkAttribute {
            attr_type: u64::from(PKCS11_CKA_SENSITIVE),
            value: true_value.clone(),
        },
        CkAttribute {
            attr_type: u64::from(PKCS11_CKA_EXTRACTABLE),
            value: false_value.clone(),
        },
        CkAttribute {
            attr_type: FORCE_SOFTWARE_ATTRIBUTE,
            value: true_value.clone(),
        },
        CkAttribute {
            attr_type: u64::from(PKCS11_CKA_SIGN),
            value: true_value,
        },
    ];

    let mut mechanism = CkMechanism {
        mechanism_type: u64::from(PKCS11_CKM_RSA_PKCS_KEY_PAIR_GEN),
        parameter: Vec::new(),
    };
    let mut key_pair = KeyPairHandles::default();
    let ok = perform_with_retries(chaps_session, |session| {
        session.generate_key_pair(
            &mut mechanism,
            &mut pub_attributes,
            &mut priv_attributes,
            &mut key_pair.public_key,
            &mut key_pair.private_key,
        )
    });
    if !ok {
        return None;
    }
    Some(key_pair)
}

/// `ExtractModulus`: reads the modulus of the public key. The buffer has 256
/// bytes, as in the C++ code, and is returned whole.
fn extract_modulus(
    chaps_session: &mut dyn ChapsSlotSession,
    pub_key_handle: CkObjectHandle,
) -> Option<Vec<u8>> {
    let mut attrs = vec![CkAttribute {
        attr_type: u64::from(PKCS11_CKA_MODULUS),
        value: vec![0u8; 256],
    }];
    let ok = perform_with_retries(chaps_session, |session| {
        session.get_attribute_value(pub_key_handle, &mut attrs)
    });
    if !ok {
        return None;
    }
    attrs.pop().map(|attr| attr.value)
}

/// `IsKeySoftwareBacked`: whether Chaps holds the private key in software.
/// `None` when the attribute cannot be read.
fn is_key_software_backed(
    chaps_session: &mut dyn ChapsSlotSession,
    private_key_handle: CkObjectHandle,
) -> Option<bool> {
    let mut attrs = vec![CkAttribute {
        attr_type: KEY_IN_SOFTWARE_ATTRIBUTE,
        value: vec![0u8],
    }];
    let ok = perform_with_retries(chaps_session, |session| {
        session.get_attribute_value(private_key_handle, &mut attrs)
    });
    if !ok {
        return None;
    }
    // CK_BBOOL is one byte, and CK_FALSE is 0.
    Some(
        attrs
            .first()
            .is_some_and(|attr| attr.value.first().is_some_and(|&byte| byte != 0)),
    )
}

/// `CreateNssCkaId`: the NSS key ID of the public key of `key_pair`. `None`
/// when the modulus or the ID cannot be read.
fn create_nss_cka_id<N: NssSlotOps>(
    chaps_session: &mut dyn ChapsSlotSession,
    key_pair: &KeyPairHandles,
    nss: &N,
) -> Option<Vec<u8>> {
    let modulus = extract_modulus(chaps_session, key_pair.public_key)?;
    nss.make_id_from_pub_key(&modulus)
}

/// `SetCkaId`: sets the CKA_ID of the private key, then of the public key.
fn set_cka_id(
    chaps_session: &mut dyn ChapsSlotSession,
    key_pair: &mut KeyPairHandles,
    cka_id: &[u8],
) -> bool {
    let mut attrs_set_id = vec![CkAttribute {
        attr_type: u64::from(PKCS11_CKA_ID),
        value: cka_id.to_vec(),
    }];
    let private_key = key_pair.private_key;
    if !perform_with_retries(chaps_session, |session| {
        session.set_attribute_value(private_key, &mut attrs_set_id)
    }) {
        return false;
    }
    let public_key = key_pair.public_key;
    perform_with_retries(chaps_session, |session| {
        session.set_attribute_value(public_key, &mut attrs_set_id)
    })
}

#[cfg(test)]
mod tests {
    use std::cell::{Ref, RefCell};
    use std::collections::{BTreeMap, BTreeSet};
    use std::rc::Rc;

    use chromeos_ash_s14::chaps_util::ChapsUtil;
    use chromeos_ash_s16::pkcs11_definitions::{
        PKCS11_CKA_EXTRACTABLE, PKCS11_CKA_ID, PKCS11_CKA_MODULUS, PKCS11_CKA_MODULUS_BITS,
        PKCS11_CKA_PRIVATE, PKCS11_CKA_PUBLIC_EXPONENT, PKCS11_CKA_SENSITIVE, PKCS11_CKA_SIGN,
        PKCS11_CKA_TOKEN, PKCS11_CKA_VERIFY, PKCS11_CKR_ATTRIBUTE_TYPE_INVALID,
        PKCS11_CKR_BUFFER_TOO_SMALL, PKCS11_CKR_OK, PKCS11_CKR_SESSION_CLOSED,
        PKCS11_CKR_SESSION_HANDLE_INVALID,
    };
    use chromeos_ash_s17::chaps_slot_session::{
        ChapsSlotSession, ChapsSlotSessionFactory, CkAttribute, CkMechanism, CkObjectHandle, CkRv,
        CkSlotId,
    };
    use crypto_s1::reference::{digest, Alg};

    use super::{ChapsUtilImpl, NssSlotOps, FORCE_SOFTWARE_ATTRIBUTE, KEY_IN_SOFTWARE_ATTRIBUTE};

    /// `CKR_FUNCTION_FAILED` of PKCS #11 v2.20. The header `pkcs11t.h` is not in
    /// the source tree, so the value is the one of the standard.
    const CKR_FUNCTION_FAILED: CkRv = 0x0000_0006;
    /// `CKR_OBJECT_HANDLE_INVALID` of PKCS #11 v2.20, from the same source.
    const CKR_OBJECT_HANDLE_INVALID: CkRv = 0x0000_0082;

    /// `kKeySizeBits`.
    const KEY_SIZE_BITS: u16 = 2048;
    /// The handles of the fake key pair that the fake session generates.
    const PUBLIC_HANDLE: CkObjectHandle = 1;
    const PRIVATE_HANDLE: CkObjectHandle = 2;

    /// The modulus of the fake key pair: 256 bytes with the top bit set. The C++
    /// test generates a real RSA key on an NSS database, which this fake does
    /// not do.
    fn fake_modulus() -> Vec<u8> {
        (0..KEY_SIZE_BITS / 8)
            .map(|i| ((u32::from(i) * 37 + 11) % 256) as u8 | 0x80)
            .collect()
    }

    /// The key pair that the fake session generated.
    struct FakeKeyPair {
        modulus: Vec<u8>,
    }

    /// `PassedData`: what the code under test passed to the fakes, and the
    /// results that the fakes return.
    struct Shared {
        /// Whether `create_chaps_slot_session` gives a session.
        factory_success: bool,
        /// The result of each operation, by its sequence number on a session.
        operation_results: BTreeMap<usize, CkRv>,
        /// Whether `reopen_session` succeeds.
        reopen_session_success: bool,
        /// How often the code under test called `reopen_session`.
        reopen_session_call_count: usize,
        /// The slot id that the factory was given.
        slot_id: Option<CkSlotId>,
        /// The template of the public key of `generate_key_pair`.
        public_key_gen_attributes: Vec<CkAttribute>,
        /// The template of the private key of `generate_key_pair`.
        private_key_gen_attributes: Vec<CkAttribute>,
        /// The CKA_ID that was set on the public key.
        public_key_cka_id: Vec<u8>,
        /// The CKA_ID that was set on the private key.
        private_key_cka_id: Vec<u8>,
        /// The key pair of the fake token, once it is generated.
        key_pair: Option<FakeKeyPair>,
    }

    impl Default for Shared {
        fn default() -> Self {
            Self {
                factory_success: true,
                operation_results: BTreeMap::new(),
                reopen_session_success: true,
                reopen_session_call_count: 0,
                slot_id: None,
                public_key_gen_attributes: Vec::new(),
                private_key_gen_attributes: Vec::new(),
                public_key_cka_id: Vec::new(),
                private_key_cka_id: Vec::new(),
                key_pair: None,
            }
        }
    }

    /// `PK11SlotInfo`.
    #[derive(Clone, Copy, Debug)]
    struct FakeSlot {
        id: CkSlotId,
        provided_by_chaps: bool,
    }

    /// `SECKEYPublicKey`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct FakePublicKey {
        handle: CkObjectHandle,
    }

    /// `SECKEYPrivateKey`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct FakePrivateKey {
        handle: CkObjectHandle,
    }

    /// The NSS calls, answered from the fake token.
    struct FakeNss {
        shared: Rc<RefCell<Shared>>,
    }

    impl NssSlotOps for FakeNss {
        type Slot = FakeSlot;
        type PublicKey = FakePublicKey;
        type PrivateKey = FakePrivateKey;

        fn is_slot_provided_by_chaps(&self, slot: &FakeSlot) -> bool {
            slot.provided_by_chaps
        }

        fn slot_id(&self, slot: &FakeSlot) -> CkSlotId {
            slot.id
        }

        /// `PK11_MakeIDFromPubKey`: the SHA-1 of the modulus.
        fn make_id_from_pub_key(&self, modulus: &[u8]) -> Option<Vec<u8>> {
            Some(digest(Alg::Sha1, modulus))
        }

        /// `PK11_FindKeyByKeyID`: the private key whose CKA_ID is `key_id`.
        fn find_key_by_key_id(&self, _slot: &FakeSlot, key_id: &[u8]) -> Option<FakePrivateKey> {
            let shared = self.shared.borrow();
            shared.key_pair.as_ref()?;
            (shared.private_key_cka_id == key_id).then_some(FakePrivateKey {
                handle: PRIVATE_HANDLE,
            })
        }

        /// `SECKEY_ConvertToPublicKey`.
        fn convert_to_public_key(&self, private_key: &FakePrivateKey) -> Option<FakePublicKey> {
            let shared = self.shared.borrow();
            (private_key.handle == PRIVATE_HANDLE && shared.key_pair.is_some()).then_some(
                FakePublicKey {
                    handle: PUBLIC_HANDLE,
                },
            )
        }
    }

    /// `FakeChapsSlotSessionFactory`.
    struct FakeFactory {
        shared: Rc<RefCell<Shared>>,
    }

    impl ChapsSlotSessionFactory for FakeFactory {
        fn create_chaps_slot_session(
            &self,
            slot_id: CkSlotId,
        ) -> Option<Box<dyn ChapsSlotSession>> {
            let factory_success = {
                let mut shared = self.shared.borrow_mut();
                shared.slot_id = Some(slot_id);
                shared.factory_success
            };
            if !factory_success {
                return None;
            }
            Some(Box::new(FakeChapsSession {
                shared: self.shared.clone(),
                session_ok: true,
                operation_count: 0,
            }))
        }
    }

    /// `FakeChapsSlotSession`. The session is usable until a result says that
    /// its handle is invalid, and `reopen_session` makes it usable again.
    struct FakeChapsSession {
        shared: Rc<RefCell<Shared>>,
        session_ok: bool,
        operation_count: usize,
    }

    impl FakeChapsSession {
        /// `ApplyConfiguredResult`: the result of the current operation, if the
        /// test set one.
        fn apply_configured_result(&mut self) -> CkRv {
            let current = self.operation_count;
            self.operation_count += 1;
            let configured = self
                .shared
                .borrow()
                .operation_results
                .get(&current)
                .copied();
            let Some(result) = configured else {
                return PKCS11_CKR_OK;
            };
            if result == PKCS11_CKR_SESSION_HANDLE_INVALID || result == PKCS11_CKR_SESSION_CLOSED {
                self.session_ok = false;
            }
            result
        }
    }

    /// The attributes of a template, each type once.
    fn unique_attributes(template: &[CkAttribute]) -> Vec<CkAttribute> {
        let mut seen = BTreeSet::new();
        for attribute in template {
            assert!(
                seen.insert(attribute.attr_type),
                "an attribute type is given once"
            );
        }
        template.to_vec()
    }

    impl ChapsSlotSession for FakeChapsSession {
        fn reopen_session(&mut self) -> bool {
            let mut shared = self.shared.borrow_mut();
            shared.reopen_session_call_count += 1;
            // The code under test reopens only a session that was reported invalid.
            assert!(!self.session_ok, "only an unusable session is reopened");
            if shared.reopen_session_success {
                self.session_ok = true;
                true
            } else {
                false
            }
        }

        fn create_object(
            &mut self,
            _template: &mut [CkAttribute],
            _object: &mut CkObjectHandle,
        ) -> CkRv {
            panic!("the code under test does not create objects");
        }

        fn generate_key_pair(
            &mut self,
            _mechanism: &mut CkMechanism,
            public_key_template: &mut [CkAttribute],
            private_key_template: &mut [CkAttribute],
            public_key: &mut CkObjectHandle,
            private_key: &mut CkObjectHandle,
        ) -> CkRv {
            assert!(self.session_ok, "only a usable session is used");
            let configured = self.apply_configured_result();
            if configured != PKCS11_CKR_OK {
                return configured;
            }
            {
                let mut shared = self.shared.borrow_mut();
                shared.public_key_gen_attributes = unique_attributes(public_key_template);
                shared.private_key_gen_attributes = unique_attributes(private_key_template);
                shared.key_pair = Some(FakeKeyPair {
                    modulus: fake_modulus(),
                });
            }
            *public_key = PUBLIC_HANDLE;
            *private_key = PRIVATE_HANDLE;
            PKCS11_CKR_OK
        }

        fn get_attribute_value(
            &mut self,
            object: CkObjectHandle,
            template: &mut [CkAttribute],
        ) -> CkRv {
            assert!(self.session_ok, "only a usable session is used");
            let configured = self.apply_configured_result();
            if configured != PKCS11_CKR_OK {
                return configured;
            }
            let shared = self.shared.borrow();
            let Some(key_pair) = shared.key_pair.as_ref() else {
                return CKR_OBJECT_HANDLE_INVALID;
            };
            if object == PUBLIC_HANDLE {
                let modulus_bytes = usize::from(KEY_SIZE_BITS / 8);
                if template.len() != 1 || template[0].attr_type != u64::from(PKCS11_CKA_MODULUS) {
                    return PKCS11_CKR_ATTRIBUTE_TYPE_INVALID;
                }
                if template[0].value.len() < modulus_bytes {
                    return PKCS11_CKR_BUFFER_TOO_SMALL;
                }
                template[0].value[..modulus_bytes]
                    .copy_from_slice(&key_pair.modulus[..modulus_bytes]);
                return PKCS11_CKR_OK;
            }
            if object == PRIVATE_HANDLE {
                if template.len() != 1 || template[0].attr_type != KEY_IN_SOFTWARE_ATTRIBUTE {
                    return PKCS11_CKR_ATTRIBUTE_TYPE_INVALID;
                }
                // CK_BBOOL is one byte, and CK_TRUE is 1.
                let Some(first) = template[0].value.first_mut() else {
                    return PKCS11_CKR_BUFFER_TOO_SMALL;
                };
                *first = 1;
                return PKCS11_CKR_OK;
            }
            CKR_OBJECT_HANDLE_INVALID
        }

        fn set_attribute_value(
            &mut self,
            object: CkObjectHandle,
            template: &mut [CkAttribute],
        ) -> CkRv {
            assert!(self.session_ok, "only a usable session is used");
            let configured = self.apply_configured_result();
            if configured != PKCS11_CKR_OK {
                return configured;
            }
            if template.len() != 1 || template[0].attr_type != u64::from(PKCS11_CKA_ID) {
                return PKCS11_CKR_ATTRIBUTE_TYPE_INVALID;
            }
            let mut shared = self.shared.borrow_mut();
            if shared.key_pair.is_none() {
                return CKR_OBJECT_HANDLE_INVALID;
            }
            if object == PUBLIC_HANDLE {
                shared.public_key_cka_id = template[0].value.clone();
                return PKCS11_CKR_OK;
            }
            if object == PRIVATE_HANDLE {
                shared.private_key_cka_id = template[0].value.clone();
                return PKCS11_CKR_OK;
            }
            CKR_OBJECT_HANDLE_INVALID
        }
    }

    /// The value of a CK_BBOOL attribute, if the template has it.
    fn bool_value(attributes: &[CkAttribute], attr_type: u64) -> Option<u8> {
        attributes
            .iter()
            .find(|attribute| attribute.attr_type == attr_type)
            .and_then(|attribute| attribute.value.first().copied())
    }

    /// The value of a CK_ULONG attribute, if the template has it.
    fn ulong_value(attributes: &[CkAttribute], attr_type: u64) -> Option<u64> {
        attributes
            .iter()
            .find(|attribute| attribute.attr_type == attr_type)
            .and_then(|attribute| attribute.value.get(..8))
            .and_then(|bytes| <[u8; 8]>::try_from(bytes).ok())
            .map(u64::from_le_bytes)
    }

    /// The value of a byte-string attribute, if the template has it.
    fn bytes_value(attributes: &[CkAttribute], attr_type: u64) -> Option<Vec<u8>> {
        attributes
            .iter()
            .find(|attribute| attribute.attr_type == attr_type)
            .map(|attribute| attribute.value.clone())
    }

    /// `ChapsUtilImplTest`. The slot is not provided by Chaps, and the test
    /// treats every slot as one that is.
    struct Fixture {
        shared: Rc<RefCell<Shared>>,
        util: ChapsUtilImpl<FakeNss>,
        slot: FakeSlot,
    }

    impl Fixture {
        fn new() -> Self {
            let shared = Rc::new(RefCell::new(Shared::default()));
            let mut util = ChapsUtilImpl::new(
                Box::new(FakeFactory {
                    shared: shared.clone(),
                }),
                FakeNss {
                    shared: shared.clone(),
                },
            );
            util.set_is_chaps_provided_slot_for_testing(true);
            Self {
                shared,
                util,
                slot: FakeSlot {
                    id: 3,
                    provided_by_chaps: false,
                },
            }
        }

        fn shared(&self) -> Ref<'_, Shared> {
            self.shared.borrow()
        }

        fn set_result(&self, operation: usize, result: CkRv) {
            self.shared
                .borrow_mut()
                .operation_results
                .insert(operation, result);
        }

        /// `GenerateSoftwareBackedRSAKey` with a 2048-bit key.
        fn generate(&self) -> bool {
            let mut public_key = FakePublicKey::default();
            let mut private_key = FakePrivateKey::default();
            self.util.generate_software_backed_rsa_key(
                &self.slot,
                KEY_SIZE_BITS,
                &mut public_key,
                &mut private_key,
            )
        }
    }

    #[test]
    fn generate_software_key_pair_success() {
        let fx = Fixture::new();
        assert!(fx.generate());

        let shared = fx.shared();
        // The factory got the id of the slot.
        assert_eq!(shared.slot_id, Some(fx.slot.id));

        // The attributes of the public key.
        let public_attributes = &shared.public_key_gen_attributes;
        assert_eq!(public_attributes.len(), 5);
        assert_eq!(
            bool_value(public_attributes, u64::from(PKCS11_CKA_TOKEN)),
            Some(1)
        );
        assert_eq!(
            bool_value(public_attributes, u64::from(PKCS11_CKA_PRIVATE)),
            Some(0)
        );
        assert_eq!(
            bool_value(public_attributes, u64::from(PKCS11_CKA_VERIFY)),
            Some(1)
        );
        assert_eq!(
            ulong_value(public_attributes, u64::from(PKCS11_CKA_MODULUS_BITS)),
            Some(2048)
        );
        assert_eq!(
            bytes_value(public_attributes, u64::from(PKCS11_CKA_PUBLIC_EXPONENT)),
            Some(vec![0x01, 0x00, 0x01])
        );

        // The attributes of the private key.
        let private_attributes = &shared.private_key_gen_attributes;
        assert_eq!(private_attributes.len(), 6);
        assert_eq!(
            bool_value(private_attributes, u64::from(PKCS11_CKA_TOKEN)),
            Some(1)
        );
        assert_eq!(
            bool_value(private_attributes, u64::from(PKCS11_CKA_PRIVATE)),
            Some(1)
        );
        assert_eq!(
            bool_value(private_attributes, u64::from(PKCS11_CKA_SENSITIVE)),
            Some(1)
        );
        assert_eq!(
            bool_value(private_attributes, u64::from(PKCS11_CKA_EXTRACTABLE)),
            Some(0)
        );
        assert_eq!(
            bool_value(private_attributes, FORCE_SOFTWARE_ATTRIBUTE),
            Some(1)
        );
        assert_eq!(
            bool_value(private_attributes, u64::from(PKCS11_CKA_SIGN)),
            Some(1)
        );

        // The CKA_ID of both keys is the ID that NSS gives the key: the SHA-1 of
        // its modulus.
        let modulus = &shared
            .key_pair
            .as_ref()
            .expect("a key pair was generated")
            .modulus;
        let expected_cka_id = digest(Alg::Sha1, modulus);
        assert_eq!(shared.public_key_cka_id, expected_cka_id);
        assert_eq!(shared.private_key_cka_id, expected_cka_id);
    }

    #[test]
    fn not_chaps_provided_slot() {
        let mut fx = Fixture::new();
        fx.util.set_is_chaps_provided_slot_for_testing(false);
        assert!(!fx.generate());
    }

    #[test]
    fn chaps_slot_session_factory_failure() {
        let fx = Fixture::new();
        fx.shared.borrow_mut().factory_success = false;
        assert!(!fx.generate());
        // The factory got the id of the slot.
        assert_eq!(fx.shared().slot_id, Some(fx.slot.id));
    }

    #[test]
    fn operation_fails() {
        let fx = Fixture::new();
        fx.set_result(0, CKR_FUNCTION_FAILED);
        assert!(!fx.generate());
    }

    #[test]
    fn handles_invalid_session_handle_reopen_ok() {
        let fx = Fixture::new();
        fx.set_result(0, PKCS11_CKR_SESSION_HANDLE_INVALID);
        assert!(fx.generate());
        assert_eq!(fx.shared().reopen_session_call_count, 1);
    }

    #[test]
    fn handles_invalid_session_handle_reopen_twice_ok() {
        let fx = Fixture::new();
        fx.set_result(0, PKCS11_CKR_SESSION_HANDLE_INVALID);
        fx.set_result(1, PKCS11_CKR_SESSION_CLOSED);
        assert!(fx.generate());
        assert_eq!(fx.shared().reopen_session_call_count, 2);
    }

    #[test]
    fn handles_invalid_session_handle_reopen_gives_up() {
        let fx = Fixture::new();
        for operation in 0..=5 {
            fx.set_result(operation, PKCS11_CKR_SESSION_HANDLE_INVALID);
        }
        assert!(!fx.generate());
        assert_eq!(fx.shared().reopen_session_call_count, 5);
    }

    #[test]
    fn handles_invalid_session_handle_reopen_fails() {
        let fx = Fixture::new();
        fx.set_result(0, PKCS11_CKR_SESSION_HANDLE_INVALID);
        fx.shared.borrow_mut().reopen_session_success = false;
        assert!(!fx.generate());
        assert_eq!(fx.shared().reopen_session_call_count, 1);
    }
}
