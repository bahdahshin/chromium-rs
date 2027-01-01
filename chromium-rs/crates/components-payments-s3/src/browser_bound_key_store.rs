// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/payments/content/browser_binding/browser_bound_key_store.h`.
//!
//! `BrowserBoundKeyStore` is a reference-counted interface in C++. The key
//! type is an associated type, since the key classes are in another slice. The
//! factory `GetBrowserBoundKeyStoreInstance` is defined in the desktop and
//! Android sources, which are not in this crate.

use device_fido_s5::public_key_credential_params::CredentialInfo;

/// `BrowserBoundKeyStore::CredentialInfoList`.
pub type CredentialInfoList = Vec<CredentialInfo>;

/// `BrowserBoundKeyStore::Config`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    /// The keychain access group, which is text.
    pub keychain_access_group: String,
}

/// `payments::BrowserBoundKeyStore`.
pub trait BrowserBoundKeyStore {
    /// `payments::BrowserBoundKey`.
    type BrowserBoundKey;

    /// `GetOrCreateBrowserBoundKeyForCredentialId(credential_id,
    /// allowed_credentials)`: returns the key, or `None` when there is none.
    fn get_or_create_browser_bound_key_for_credential_id(
        &self,
        credential_id: &[u8],
        allowed_credentials: &CredentialInfoList,
    ) -> Option<Box<Self::BrowserBoundKey>>;

    /// `DeleteBrowserBoundKey(bbk_id)`.
    fn delete_browser_bound_key(&self, bbk_id: Vec<u8>);

    /// `GetDeviceSupportsHardwareKeys()`.
    fn get_device_supports_hardware_keys(&self) -> bool;
}
