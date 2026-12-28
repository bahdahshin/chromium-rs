// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/auth_mojom_traits.{h,cc}`: the `Read`
//! functions of the `AuthChallengeInfo` and `AuthCredentials` struct traits.
//!
//! The C++ `Read` returns false when a field is invalid. Here each `read`
//! returns `None`, and the caller then rejects the whole message.
//!
//! The `url::SchemeHostPort` read is the C++ `url/mojom/scheme_host_port_mojom_traits.cc`
//! `Read`. It is included here because only this file uses it.

use chromium_mojom::services::network::public::mojom::auth as mojom;
use chromium_mojom::url::mojom::scheme_host_port::SchemeHostPort as MojomSchemeHostPort;
use net_base_s4::auth::{AuthChallengeInfo, AuthCredentials};
use third_party_api::icu::Idna;
use url_s3::scheme_host_port::SchemeHostPort;

/// `url::mojom::SchemeHostPortDataView` `Read` as in
/// `url/mojom/scheme_host_port_mojom_traits.cc`. The tuple is checked when it
/// is not empty. An empty tuple (no scheme, no host, port 0) is accepted.
fn read_scheme_host_port(idna: &dyn Idna, data: &MojomSchemeHostPort) -> Option<SchemeHostPort> {
    let out = SchemeHostPort::new(
        idna,
        data.scheme.as_bytes(),
        data.host.as_bytes(),
        data.port,
    );
    if out.is_valid() || (data.scheme.is_empty() && data.host.is_empty() && data.port == 0) {
        Some(out)
    } else {
        None
    }
}

/// `StructTraits<AuthChallengeInfoDataView, net::AuthChallengeInfo>::Read`.
/// `idna` is the IDNA implementation that the SchemeHostPort constructor uses.
pub fn read_auth_challenge_info(
    idna: &dyn Idna,
    data: &mojom::AuthChallengeInfo,
) -> Option<AuthChallengeInfo> {
    let challenger = read_scheme_host_port(idna, &data.challenger)?;
    Some(AuthChallengeInfo {
        is_proxy: data.is_proxy,
        challenger,
        scheme: data.scheme.clone(),
        realm: data.realm.clone(),
        challenge: data.challenge.clone(),
        path: data.path.clone(),
    })
}

/// `StructTraits<AuthCredentialsDataView, net::AuthCredentials>::Read`.
/// The mojom strings are UTF-8, and the credentials hold UTF-16 as in C++.
/// `encode_utf16` accepts every string, so this never fails.
pub fn read_auth_credentials(data: &mojom::AuthCredentials) -> Option<AuthCredentials> {
    let username: Vec<u16> = data.username.encode_utf16().collect();
    let password: Vec<u16> = data.password.encode_utf16().collect();
    Some(AuthCredentials::from_parts(&username, &password))
}

/// `StructTraits<AuthChallengeInfoDataView, net::AuthChallengeInfo>::is_proxy`.
pub fn is_proxy(auth_challenge_info: &AuthChallengeInfo) -> bool {
    auth_challenge_info.is_proxy
}

/// `StructTraits<AuthChallengeInfoDataView, net::AuthChallengeInfo>::challenger`.
pub fn challenger(auth_challenge_info: &AuthChallengeInfo) -> &SchemeHostPort {
    &auth_challenge_info.challenger
}

/// `StructTraits<AuthChallengeInfoDataView, net::AuthChallengeInfo>::scheme`.
pub fn scheme(auth_challenge_info: &AuthChallengeInfo) -> &str {
    &auth_challenge_info.scheme
}

/// `StructTraits<AuthChallengeInfoDataView, net::AuthChallengeInfo>::realm`.
pub fn realm(auth_challenge_info: &AuthChallengeInfo) -> &str {
    &auth_challenge_info.realm
}

/// `StructTraits<AuthChallengeInfoDataView, net::AuthChallengeInfo>::challenge`.
pub fn challenge(auth_challenge_info: &AuthChallengeInfo) -> &str {
    &auth_challenge_info.challenge
}

/// `StructTraits<AuthChallengeInfoDataView, net::AuthChallengeInfo>::path`.
pub fn path(auth_challenge_info: &AuthChallengeInfo) -> &str {
    &auth_challenge_info.path
}

/// `StructTraits<AuthCredentialsDataView, net::AuthCredentials>::username`: the
/// username of the credentials, as UTF-16 units.
pub fn username(auth_credentials: &AuthCredentials) -> &[u16] {
    auth_credentials.username()
}

/// `StructTraits<AuthCredentialsDataView, net::AuthCredentials>::password`: the
/// password of the credentials, as UTF-16 units.
pub fn password(auth_credentials: &AuthCredentials) -> &[u16] {
    auth_credentials.password()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoIdna;
    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    fn challenge(scheme: &str, host: &str, port: u16) -> mojom::AuthChallengeInfo {
        mojom::AuthChallengeInfo {
            is_proxy: true,
            challenger: MojomSchemeHostPort {
                scheme: scheme.to_string(),
                host: host.to_string(),
                port,
            },
            scheme: "basic".to_string(),
            realm: "realm".to_string(),
            challenge: "Basic realm=\"realm\"".to_string(),
            path: "/path".to_string(),
        }
    }

    #[test]
    fn reads_challenge_fields() {
        let out =
            read_auth_challenge_info(&NoIdna, &challenge("https", "example.com", 443)).unwrap();
        assert!(out.is_proxy);
        assert_eq!(out.challenger.scheme(), b"https");
        assert_eq!(out.challenger.host(), b"example.com");
        assert_eq!(out.challenger.port(), 443);
        assert_eq!(out.scheme, "basic");
        assert_eq!(out.realm, "realm");
        assert_eq!(out.challenge, "Basic realm=\"realm\"");
        assert_eq!(out.path, "/path");
    }

    #[test]
    fn accepts_empty_challenger() {
        let out = read_auth_challenge_info(&NoIdna, &challenge("", "", 0)).unwrap();
        assert!(!out.challenger.is_valid());
    }

    #[test]
    fn rejects_invalid_challenger() {
        // A scheme with no host is not valid, and the input is not empty.
        assert!(read_auth_challenge_info(&NoIdna, &challenge("https", "", 443)).is_none());
    }

    #[test]
    fn reads_credentials_as_utf16() {
        let data = mojom::AuthCredentials {
            username: "user\u{00e9}".to_string(),
            password: "p\u{1F600}".to_string(),
        };
        let out = read_auth_credentials(&data).unwrap();
        let expected = AuthCredentials::from_parts(
            &"user\u{00e9}".encode_utf16().collect::<Vec<_>>(),
            &"p\u{1F600}".encode_utf16().collect::<Vec<_>>(),
        );
        assert_eq!(out, expected);
    }

    #[test]
    fn getters_return_the_challenge_fields() {
        let info =
            read_auth_challenge_info(&NoIdna, &challenge("https", "example.com", 443)).unwrap();
        assert!(super::is_proxy(&info));
        assert_eq!(super::challenger(&info).host(), b"example.com");
        assert_eq!(super::scheme(&info), "basic");
        assert_eq!(super::realm(&info), "realm");
        assert_eq!(super::challenge(&info), "Basic realm=\"realm\"");
        assert_eq!(super::path(&info), "/path");
    }

    #[test]
    fn credential_getters_return_utf16_units() {
        let data = mojom::AuthCredentials {
            username: "ab".to_string(),
            password: "c".to_string(),
        };
        let out = read_auth_credentials(&data).unwrap();
        assert_eq!(
            super::username(&out),
            &[u16::from(b'a'), u16::from(b'b')][..]
        );
        assert_eq!(super::password(&out), &[u16::from(b'c')][..]);
    }
}
