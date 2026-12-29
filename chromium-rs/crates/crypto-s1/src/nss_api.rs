// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The NSS calls that the crate makes. NSS is not ported: the caller supplies an
//! implementation.
//!
//! A slot is owned: its `Drop` calls `PK11_FreeSlot`. A module is not owned: NSS
//! keeps it, and the crate only destroys one that failed to load.

/// The algorithms whose policy the crate sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlgorithmOid {
    /// `SEC_OID_MD5`.
    Md5,
    /// `SEC_OID_PKCS1_MD5_WITH_RSA_ENCRYPTION`.
    Pkcs1Md5WithRsaEncryption,
}

pub trait NssLibrary {
    /// A `PK11SlotInfo`. Dropping it frees the reference.
    type Slot;
    /// A `SECMODModule`. NSS owns it.
    type Module;
    /// A `PK11Context`, freed by `PK11_DestroyContext`.
    type Context;
    /// A `PK11SlotList`.
    type SlotList;
    /// A `SECKEYPublicKeyList`.
    type PublicKeyList;
    /// A `PK11SymKey`.
    type SymKey;
    /// A `SECKEYPublicKey`.
    type PublicKey;
    /// A `SECKEYPrivateKey`.
    type PrivateKey;
    /// A `SECAlgorithmID`.
    type AlgorithmId;
    /// A `SECItem`.
    type Item;
    /// A `PLArenaPool`.
    type Arena;
    /// A `CERTSubjectPublicKeyInfo`.
    type SubjectPublicKeyInfo;
    /// A `CERTCertList`.
    type CertList;

    /// `PR_Init(PR_USER_THREAD, PR_PRIORITY_NORMAL, 0)`.
    fn pr_init(&self);
    /// `NSS_VersionCheck`. Returns true if the library is at least `version`.
    fn version_check(&self, version: &str) -> bool;
    /// `NSS_InitReadWrite`. Returns true on `SECSuccess`. Used on Linux.
    fn init_read_write(&self, config_dir: &str) -> bool;
    /// `NSS_Init`, which opens the database read-only. Returns true on
    /// `SECSuccess`. Used on ChromeOS.
    fn init_read_only(&self, config_dir: &str) -> bool;
    /// `NSS_NoDB_Init(nullptr)`. Returns true on `SECSuccess`.
    fn no_db_init(&self) -> bool;
    /// `PK11_SetPasswordFunc`, with a callback that uses the delegate of the
    /// call. The callback is [`crate::nss_util::pkcs11_password_func`].
    fn set_password_func(&self);
    /// `PK11_GetInternalKeySlot`.
    fn internal_key_slot(&self) -> Option<Self::Slot>;
    /// `PK11_NeedUserInit`.
    fn need_user_init(&self, slot: &Self::Slot) -> bool;
    /// `PK11_InitPin(slot, nullptr, nullptr)`.
    fn init_pin(&self, slot: &Self::Slot);
    /// `NSS_SetAlgorithmPolicy(oid, 0, NSS_USE_ALG_IN_CERT_SIGNATURE)`.
    fn set_cert_signature_policy(&self, oid: AlgorithmOid);
    /// `SECMOD_OpenUserDB`. Returns `None` on failure.
    fn open_user_db(&self, modspec: &str) -> Option<Self::Slot>;
    /// `PK11_ReferenceSlot`.
    fn reference_slot(&self, slot: &Self::Slot) -> Self::Slot;
    /// `PK11_GetSlotID`.
    fn slot_id(&self, slot: &Self::Slot) -> u64;
    /// `SECMOD_CloseUserDB`. Returns true on `SECSuccess`.
    fn close_user_db(&self, slot: &Self::Slot) -> bool;
    /// `SECMOD_GetReadLock` on the default module list.
    fn get_read_lock(&self);
    /// `SECMOD_ReleaseReadLock` on the default module list.
    fn release_read_lock(&self);
    /// `SECMOD_LoadUserModule(modparams, nullptr, PR_FALSE)`.
    fn load_user_module(&self, modparams: &str) -> Option<Self::Module>;
    /// `module->loaded`.
    fn module_loaded(&self, module: &Self::Module) -> bool;
    /// `SECMOD_DestroyModule`.
    fn destroy_module(&self, module: Self::Module);
    /// The text of the last NSS error, or `None` if there is none
    /// (`PR_GetErrorTextLength` is zero).
    fn error_text(&self) -> Option<String>;
    /// `PR_GetError`.
    fn error_code(&self) -> i32;
    /// `PR_GetOSError`.
    fn os_error_code(&self) -> i32;
}
