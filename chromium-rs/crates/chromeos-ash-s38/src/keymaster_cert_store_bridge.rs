// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/experiences/arc/keymaster/cert_store_bridge.h` and `.cc`.
//!
//! The `keymaster::mojom::CertStoreInstance` interface and its `ChromeOsKey` type
//! are not in `chromium-mojom`. The interface is [`CertStoreInstance`], and the
//! key type is the parameter `K`.

use chromium_mojom::bindings::{PendingRemote, Remote};

use crate::mojo_invitation::OutgoingInvitation;

/// The attachment of the cert store pipe in the invitation.
const CERT_STORE_PIPE_ATTACHMENT: u64 = 1;

/// `keymaster::mojom::CertStoreInstance`: the implementation in arc-keymasterd.
pub trait CertStoreInstance<K> {
    /// `UpdatePlaceholderKeys(keys, callback)`: `callback` receives whether the
    /// update succeeded.
    fn update_placeholder_keys(&self, keys: Vec<K>, callback: Box<dyn FnOnce(bool)>);
}

/// Bridges to the cert store in arc-keymasterd.
pub struct CertStoreBridge<K: 'static> {
    /// Points to a proxy bound to the implementation in arc-keymasterd.
    cert_store_proxy: Option<Remote<dyn CertStoreInstance<K>>>,
}

impl<K: 'static> Default for CertStoreBridge<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: 'static> CertStoreBridge<K> {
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
            // "CertStoreBridge could not bind to invitation"
            return;
        };
        self.cert_store_proxy = Some(PendingRemote::bind(pipe));
    }

    /// Whether the proxy is bound and its pipe is still connected. A proxy whose
    /// pipe closed is unbound, as the C++ disconnect handler resets it.
    pub fn is_proxy_bound(&self) -> bool {
        self.cert_store_proxy
            .as_ref()
            .is_some_and(Remote::is_connected)
    }

    /// Updates the latest information about Chrome OS keys to arc-keymasterd.
    /// `callback` is called with `false` when the proxy is not bound.
    pub fn update_placeholder_keys_in_keymaster(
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
}
