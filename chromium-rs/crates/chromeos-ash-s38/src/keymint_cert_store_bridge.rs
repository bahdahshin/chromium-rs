// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/experiences/arc/keymint/cert_store_bridge_keymint.h` and `.cc`.
//!
//! The `keymint::mojom::CertStoreInstance` interface and its `ChromeOsKey` type are
//! not in `chromium-mojom`. The interface is [`CertStoreInstance`], and the key type
//! is the parameter `K`.

use chromium_mojom::bindings::{PendingRemote, Remote};

use crate::mojo_invitation::OutgoingInvitation;

/// The attachment of the cert store pipe in the invitation.
const CERT_STORE_PIPE_ATTACHMENT: u64 = 1;

/// `keymint::mojom::CertStoreInstance`: the implementation in arc-keymintd.
pub trait CertStoreInstance<K> {
    /// `UpdatePlaceholderKeys(keys, callback)`: `callback` receives whether the
    /// update succeeded.
    fn update_placeholder_keys(&self, keys: Vec<K>, callback: Box<dyn FnOnce(bool)>);

    /// `SetSerialNumber(serial_number)`.
    fn set_serial_number(&self, serial_number: &str);
}

/// Bridges to the cert store in arc-keymintd.
pub struct CertStoreBridgeKeyMint<K: 'static> {
    /// Points to a proxy bound to the implementation in arc-keymintd.
    cert_store_proxy: Option<Remote<dyn CertStoreInstance<K>>>,
}

impl<K: 'static> Default for CertStoreBridgeKeyMint<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: 'static> CertStoreBridgeKeyMint<K> {
    /// The constructor. The bridge is not bound until [`Self::bind_to_invitation`].
    pub fn new() -> Self {
        Self {
            cert_store_proxy: None,
        }
    }

    /// Attaches a new message pipe to the invitation and binds it to the cert
    /// store instance proxy.
    pub fn bind_to_invitation(&mut self, invitation: &mut impl OutgoingInvitation) {
        let Some(pipe) = invitation
            .attach_message_pipe_by_id::<dyn CertStoreInstance<K>>(CERT_STORE_PIPE_ATTACHMENT)
        else {
            // "CertStoreBridgeKeyMint could not bind to invitation"
            return;
        };
        self.cert_store_proxy = Some(PendingRemote::bind(pipe));
    }

    /// Whether the proxy is bound and its pipe is still connected.
    pub fn is_proxy_bound(&self) -> bool {
        self.cert_store_proxy
            .as_ref()
            .is_some_and(Remote::is_connected)
    }

    /// Updates the latest information about Chrome OS keys to arc-keymintd.
    /// `callback` is called with `false` when the proxy is not bound.
    pub fn update_placeholder_keys_in_key_mint(
        &self,
        keys: Vec<K>,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        match self
            .cert_store_proxy
            .as_ref()
            .filter(|proxy| proxy.is_connected())
        {
            Some(proxy) => {
                proxy.call(move |cert_store| cert_store.update_placeholder_keys(keys, callback));
            }
            None => {
                // "Tried to update placeholders but cert store is not bound"
                callback(false);
            }
        }
    }

    /// Sets the ARCVM serial number in arc-keymintd. Nothing is sent when the
    /// proxy is not bound; the C++ logs an error for that.
    pub fn set_serial_number(&self, serial_number: &str) {
        let serial_number = serial_number.to_owned();
        if let Some(proxy) = self
            .cert_store_proxy
            .as_ref()
            .filter(|proxy| proxy.is_connected())
        {
            proxy.call(move |cert_store| cert_store.set_serial_number(&serial_number));
        }
    }
}
