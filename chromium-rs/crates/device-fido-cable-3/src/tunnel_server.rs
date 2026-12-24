// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tunnel server domains and URLs, from the `tunnelserver` namespace of
//! `v2_handshake.cc`.

use crate::traits::Crypto;
use crate::util::base64url_no_padding;
use chromium_base::strings::hex_encode;

/// `kAssignedDomains`: the defined tunnel servers, at values 0 and 1.
pub const ASSIGNED_DOMAINS: [&str; 2] = ["cable.ua5v.com", "cable.auth.com"];

/// `tunnelserver::KnownDomainID`, a `StrongAlias` of `uint16_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KnownDomainId(u16);

impl KnownDomainId {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    pub const fn value(self) -> u16 {
        self.0
    }
}

/// `ToKnownDomainID`. Values 0 and 1 are assigned. Values from 256 up are
/// hashed domains. Values from 2 to 255 are assigned but unknown, so `None`.
pub fn to_known_domain_id(domain: u16) -> Option<KnownDomainId> {
    if domain >= 256 || usize::from(domain) < ASSIGNED_DOMAINS.len() {
        Some(KnownDomainId::new(domain))
    } else {
        None
    }
}

/// The prefix of the hashed-domain template, `"caBLEv2 tunnel server domain"`.
const HASHED_DOMAIN_PREFIX: &[u8] = b"caBLEv2 tunnel server domain";
const BASE32_CHARS: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
const HASHED_TLDS: [&str; 4] = ["com", "org", "net", "info"];

/// `DecodeDomain`: the domain as a dotted string.
///
/// Returns `None` where the C++ CHECK-fails: for values 2 to 255, which are
/// assigned but unknown.
pub fn decode_domain<C: Crypto>(crypto: &C, domain: KnownDomainId) -> Option<String> {
    let value = domain.value();
    if value < 256 {
        return ASSIGNED_DOMAINS
            .get(usize::from(value))
            .map(|s| (*s).to_owned());
    }

    // The template is the 28-byte prefix, the domain as a little-endian
    // 16-bit value, and one NUL byte, for 31 bytes in all.
    let mut templ = Vec::with_capacity(HASHED_DOMAIN_PREFIX.len() + 3);
    templ.extend_from_slice(HASHED_DOMAIN_PREFIX);
    templ.extend_from_slice(&value.to_le_bytes());
    templ.push(0);

    let digest = crypto.sha256(&templ);
    // The C++ reads the first eight bytes in native byte order.
    let mut result = u64::from_ne_bytes(*digest.first_chunk::<8>()?);

    // The low two bits pick the TLD. The rest gives the name, in base 32
    // with the least significant digit first.
    let tld_value = usize::try_from(result & 3).ok()?;
    result >>= 2;

    let mut ret = String::from("cable.");
    while result != 0 {
        let digit = BASE32_CHARS.get(usize::try_from(result & 31).ok()?)?;
        ret.push(char::from(*digit));
        result >>= 5;
    }
    ret.push('.');
    ret.push_str(HASHED_TLDS.get(tld_value)?);
    Some(ret)
}

/// `GetNewTunnelURL`: the WebSocket URL for creating a tunnel.
///
/// Returns a string, not a `GURL`. The C++ DCHECK that the URL is valid is
/// not reproduced. Returns `None` where `decode_domain` does.
pub fn get_new_tunnel_url<C: Crypto>(
    crypto: &C,
    domain: KnownDomainId,
    id: &[u8; 16],
) -> Option<String> {
    Some(format!(
        "wss://{}/cable/new/{}",
        decode_domain(crypto, domain)?,
        hex_encode(id)
    ))
}

/// `GetConnectURL`: the WebSocket URL for connecting to an existing tunnel.
pub fn get_connect_url<C: Crypto>(
    crypto: &C,
    domain: KnownDomainId,
    routing_id: &[u8; 3],
    id: &[u8; 16],
) -> Option<String> {
    Some(format!(
        "wss://{}/cable/connect/{}/{}",
        decode_domain(crypto, domain)?,
        hex_encode(routing_id),
        hex_encode(id)
    ))
}

/// `GetContactURL`: the URL for contacting a previously paired authenticator.
pub fn get_contact_url<C: Crypto>(
    crypto: &C,
    tunnel_server: KnownDomainId,
    contact_id: &[u8],
) -> Option<String> {
    Some(format!(
        "wss://{}/cable/contact/{}",
        decode_domain(crypto, tunnel_server)?,
        base64url_no_padding(contact_id)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::NoCrypto;

    #[test]
    fn assigned_domains_decode_without_hashing() {
        // The fake panics if it is asked for a hash, so this also checks that
        // assigned domains never reach the hash.
        let domain = KnownDomainId::new(0);
        assert_eq!(
            decode_domain(&NoCrypto, domain).as_deref(),
            Some("cable.ua5v.com")
        );
        let url = get_new_tunnel_url(&NoCrypto, domain, &[0; 16]);
        assert!(url.is_some_and(|u| u.contains("//cable.ua5v.com/")));
    }

    #[test]
    fn assigned_but_unknown_domains_are_rejected() {
        for v in 2..256u16 {
            assert_eq!(to_known_domain_id(v), None);
        }
        assert_eq!(to_known_domain_id(0), Some(KnownDomainId::new(0)));
        assert_eq!(to_known_domain_id(1), Some(KnownDomainId::new(1)));
        assert_eq!(to_known_domain_id(256), Some(KnownDomainId::new(256)));
        assert_eq!(decode_domain(&NoCrypto, KnownDomainId::new(2)), None);
    }
}
