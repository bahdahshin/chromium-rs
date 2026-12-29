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

/// `CKA_VENDOR_DEFINED`, the first attribute of the vendor range. The
/// `KEY_IN_SOFTWARE_ATTRIBUTE` of Chaps is `CKA_VENDOR_DEFINED + 1`.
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
            .is_some_and(|attr| attr.value.first() == Some(&1)),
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
