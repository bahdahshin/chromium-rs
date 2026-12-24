// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Encrypted ephemeral IDs for BLE adverts, from the `eid` namespace of
//! `v2_handshake.cc`.

use std::iter;

use crate::constants::{CABLE_EID_SIZE, NONCE_SIZE, ROUTING_ID_SIZE};
use crate::traits::Crypto;
use crate::tunnel_server::{to_known_domain_id, KnownDomainId};
use crate::util::constant_time_eq;

/// `eid::Components`: the fields of a decrypted EID.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Components {
    pub tunnel_server_domain: KnownDomainId,
    pub routing_id: [u8; ROUTING_ID_SIZE],
    pub nonce: [u8; NONCE_SIZE],
}

/// `eid::FromComponents`. The layout is one zero byte, the nonce, the routing
/// ID, then the domain in native byte order. The domain is written with
/// `byte_span_from_ref`, so it is not big-endian.
pub fn from_components(components: &Components) -> [u8; CABLE_EID_SIZE] {
    let domain = components.tunnel_server_domain.value().to_ne_bytes();
    let fields = iter::once(0u8)
        .chain(components.nonce.iter().copied())
        .chain(components.routing_id.iter().copied())
        .chain(domain.iter().copied());
    let mut eid = [0u8; CABLE_EID_SIZE];
    // The field sizes add up to exactly CABLE_EID_SIZE (1 + 10 + 3 + 2).
    for (dst, byte) in eid.iter_mut().zip(fields) {
        *dst = byte;
    }
    eid
}

/// `eid::ToComponents`. Returns `None` where the C++ CHECK-fails: when the
/// domain is not a known domain. EIDs from `decrypt` are always valid.
pub fn to_components(eid: &[u8; CABLE_EID_SIZE]) -> Option<Components> {
    // The first byte is reserved and skipped.
    let (_, rest) = eid.split_first()?;
    let (nonce, rest) = rest.split_first_chunk::<NONCE_SIZE>()?;
    let (routing_id, rest) = rest.split_first_chunk::<ROUTING_ID_SIZE>()?;
    let (domain, _) = rest.split_first_chunk::<2>()?;
    let domain = to_known_domain_id(u16::from_ne_bytes(*domain))?;
    Some(Components {
        tunnel_server_domain: domain,
        routing_id: *routing_id,
        nonce: *nonce,
    })
}

/// Splits the 64-byte EID key into its AES-256 key and HMAC-SHA256 key.
fn split_key(key: &[u8; 64]) -> Option<(&[u8; 32], &[u8; 32])> {
    let (aes_key, rest) = key.split_first_chunk::<32>()?;
    let hmac_key = rest.first_chunk::<32>()?;
    Some((aes_key, hmac_key))
}

/// `eid::Encrypt`. Encrypts one block with AES-256, then appends the first
/// four bytes of HMAC-SHA256 over the ciphertext.
pub fn encrypt<C: Crypto>(
    crypto: &C,
    eid: &[u8; CABLE_EID_SIZE],
    key: &[u8; 64],
) -> Option<[u8; CABLE_EID_SIZE + 4]> {
    let (aes_key, hmac_key) = split_key(key)?;
    let ciphertext = crypto.aes256_encrypt_block(aes_key, eid);
    let mac = crypto.hmac_sha256(hmac_key, &ciphertext);
    let mut advert = [0u8; CABLE_EID_SIZE + 4];
    let bytes = ciphertext.iter().chain(mac.iter().take(4)).copied();
    for (dst, byte) in advert.iter_mut().zip(bytes) {
        *dst = byte;
    }
    Some(advert)
}

/// `eid::Decrypt`. Returns `None` if the tag does not match, if the reserved
/// byte is not zero, or if the domain is not known.
pub fn decrypt<C: Crypto>(
    crypto: &C,
    advert: &[u8; CABLE_EID_SIZE + 4],
    key: &[u8; 64],
) -> Option<[u8; CABLE_EID_SIZE]> {
    let (aes_key, hmac_key) = split_key(key)?;
    let (ciphertext, tag) = advert.split_first_chunk::<CABLE_EID_SIZE>()?;
    let tag = tag.first_chunk::<4>()?;
    let calculated = crypto.hmac_sha256(hmac_key, ciphertext);
    if !constant_time_eq(calculated.first_chunk::<4>()?, tag) {
        return None;
    }

    let plaintext = crypto.aes256_decrypt_block(aes_key, ciphertext);
    // The reserved bits are the first byte. Authenticators must not set them.
    if plaintext.first() != Some(&0) {
        return None;
    }
    let domain = u16::from_ne_bytes(*plaintext.last_chunk::<2>()?);
    to_known_domain_id(domain)?;
    Some(plaintext)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eid_to_and_from_components() {
        let components = Components {
            tunnel_server_domain: KnownDomainId::new(0x0102),
            routing_id: [9, 10, 11],
            nonce: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        };
        let eid = from_components(&components);
        let components2 = to_components(&eid);
        assert_eq!(components2, Some(components));
    }

    #[test]
    fn eid_layout_is_reserved_byte_nonce_routing_and_domain() {
        let components = Components {
            tunnel_server_domain: KnownDomainId::new(0x0102),
            routing_id: [9, 10, 11],
            nonce: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        };
        let eid = from_components(&components);
        assert_eq!(eid[0], 0);
        assert_eq!(&eid[1..11], &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
        assert_eq!(&eid[11..14], &[9, 10, 11]);
        assert_eq!(&eid[14..16], &0x0102u16.to_ne_bytes());
    }

    #[test]
    fn to_components_rejects_assigned_but_unknown_domain() {
        let components = Components {
            tunnel_server_domain: KnownDomainId::new(255),
            routing_id: [0; 3],
            nonce: [0; 10],
        };
        assert_eq!(to_components(&from_components(&components)), None);
    }
}
