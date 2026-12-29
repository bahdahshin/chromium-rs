// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/content/common/credential_manager_mojom_traits.{h,cc}`.
//!
//! The C++ specialises `mojo::EnumTraits` and `mojo::StructTraits` for the
//! Credential Management types. Here each trait becomes a set of functions,
//! one per direction. Mojo's data views are not in the Rust bindings, so
//! `from_mojom` reads the whole struct at once and returns `None` where the C++
//! `Read` returns false.
//!
//! The mojom strings are Rust `String`s, so the UTF-16 strings of
//! `CredentialInfo` are converted with `String::from_utf16` and
//! `encode_utf16`. A UTF-16 string with an unpaired surrogate cannot be sent
//! that way: `credential_info_to_mojom` returns `None` for it, where the C++
//! sends it.
//!
//! The URL and origin types follow `url/mojom/url_gurl_mojom_traits.cc` and
//! `url/mojom/scheme_host_port_mojom_traits.cc`. The C++ `SchemeHostPort`
//! constructor canonicalises the host through ICU, which is the trait
//! [`Idna`] that the caller passes.

use chromium_mojom::third_party::blink::public::mojom::credentialmanagement::credential_manager as mojom;
use chromium_mojom::url::mojom::scheme_host_port::SchemeHostPort as MojomSchemeHostPort;
use chromium_mojom::url::mojom::url::Url as MojomUrl;
use components_autofill_s6::components::password_manager::core::common::credential_manager_types::{
    CredentialInfo, CredentialManagerError, CredentialMediationRequirement, CredentialType,
};
use third_party_api::icu::Idna;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

/// `url::kMaxURLChars`: the longest URL that is sent or read, in bytes.
pub const K_MAX_URL_CHARS: usize = 2 * 1024 * 1024;

/// `EnumTraits<blink::mojom::CredentialType, password_manager::CredentialType>::ToMojom`.
pub fn credential_type_to_mojom(input: CredentialType) -> mojom::CredentialType {
    match input {
        CredentialType::Empty => mojom::CredentialType::EMPTY,
        CredentialType::Password => mojom::CredentialType::PASSWORD,
        CredentialType::Federated => mojom::CredentialType::FEDERATED,
    }
}

/// `EnumTraits<blink::mojom::CredentialType, password_manager::CredentialType>::FromMojom`.
pub fn credential_type_from_mojom(input: mojom::CredentialType) -> CredentialType {
    match input {
        mojom::CredentialType::EMPTY => CredentialType::Empty,
        mojom::CredentialType::PASSWORD => CredentialType::Password,
        mojom::CredentialType::FEDERATED => CredentialType::Federated,
    }
}

/// `EnumTraits<blink::mojom::CredentialManagerError, password_manager::CredentialManagerError>::ToMojom`.
pub fn credential_manager_error_to_mojom(
    input: CredentialManagerError,
) -> mojom::CredentialManagerError {
    match input {
        CredentialManagerError::Success => mojom::CredentialManagerError::SUCCESS,
        CredentialManagerError::PendingRequest => mojom::CredentialManagerError::PENDING_REQUEST,
        CredentialManagerError::PasswordStoreUnavailable => {
            mojom::CredentialManagerError::PASSWORD_STORE_UNAVAILABLE
        }
        CredentialManagerError::Unknown => mojom::CredentialManagerError::UNKNOWN,
    }
}

/// `EnumTraits<blink::mojom::CredentialManagerError, password_manager::CredentialManagerError>::FromMojom`.
pub fn credential_manager_error_from_mojom(
    input: mojom::CredentialManagerError,
) -> CredentialManagerError {
    match input {
        mojom::CredentialManagerError::SUCCESS => CredentialManagerError::Success,
        mojom::CredentialManagerError::PENDING_REQUEST => CredentialManagerError::PendingRequest,
        mojom::CredentialManagerError::PASSWORD_STORE_UNAVAILABLE => {
            CredentialManagerError::PasswordStoreUnavailable
        }
        mojom::CredentialManagerError::UNKNOWN => CredentialManagerError::Unknown,
    }
}

/// `EnumTraits<blink::mojom::CredentialMediationRequirement, password_manager::CredentialMediationRequirement>::ToMojom`.
pub fn credential_mediation_requirement_to_mojom(
    input: CredentialMediationRequirement,
) -> mojom::CredentialMediationRequirement {
    match input {
        CredentialMediationRequirement::Silent => mojom::CredentialMediationRequirement::kSilent,
        CredentialMediationRequirement::Optional => {
            mojom::CredentialMediationRequirement::kOptional
        }
        CredentialMediationRequirement::Required => {
            mojom::CredentialMediationRequirement::kRequired
        }
        CredentialMediationRequirement::Conditional => {
            mojom::CredentialMediationRequirement::kConditional
        }
    }
}

/// `EnumTraits<blink::mojom::CredentialMediationRequirement, password_manager::CredentialMediationRequirement>::FromMojom`.
pub fn credential_mediation_requirement_from_mojom(
    input: mojom::CredentialMediationRequirement,
) -> CredentialMediationRequirement {
    match input {
        mojom::CredentialMediationRequirement::kSilent => CredentialMediationRequirement::Silent,
        mojom::CredentialMediationRequirement::kOptional => {
            CredentialMediationRequirement::Optional
        }
        mojom::CredentialMediationRequirement::kRequired => {
            CredentialMediationRequirement::Required
        }
        mojom::CredentialMediationRequirement::kConditional => {
            CredentialMediationRequirement::Conditional
        }
    }
}

/// The `url::mojom::Url` value of a GURL: the spec, or an empty string when the
/// URL is invalid or too long (`StructTraits<url::mojom::UrlDataView, GURL>::url`).
pub fn gurl_to_mojom(url: &GURL) -> MojomUrl {
    let spec = url.spec();
    let url_string = match std::str::from_utf8(spec) {
        Ok(s) if spec.len() <= K_MAX_URL_CHARS && url.is_valid() => s.to_owned(),
        _ => String::new(),
    };
    MojomUrl { url: url_string }
}

/// `StructTraits<url::mojom::UrlDataView, GURL>::Read`. An empty string is the
/// empty GURL. Any other string must parse, and be no longer than
/// `K_MAX_URL_CHARS`, or the read fails.
pub fn gurl_from_mojom(url: &MojomUrl) -> Option<GURL> {
    if url.url.len() > K_MAX_URL_CHARS {
        return None;
    }
    let parsed = gurl(&url.url);
    if !url.url.is_empty() && (!parsed.is_valid() || parsed.spec().len() > K_MAX_URL_CHARS) {
        return None;
    }
    Some(parsed)
}

/// `StructTraits<url::mojom::SchemeHostPortDataView, url::SchemeHostPort>::Read`.
/// The result is `None` when the received origin is not valid and is not empty.
pub fn scheme_host_port_from_mojom(
    idna: &dyn Idna,
    data: &MojomSchemeHostPort,
) -> Option<SchemeHostPort> {
    let out = SchemeHostPort::new(
        idna,
        data.scheme.as_bytes(),
        data.host.as_bytes(),
        data.port,
    );
    // An error if the output is not valid, unless every received value is empty.
    if out.is_valid() || (data.scheme.is_empty() && data.host.is_empty() && data.port == 0) {
        Some(out)
    } else {
        None
    }
}

/// The mojom origin of a SchemeHostPort, with its scheme and host as strings.
/// A scheme or host that is not UTF-8 gives `None`, as it cannot be sent.
pub fn scheme_host_port_to_mojom(origin: &SchemeHostPort) -> Option<MojomSchemeHostPort> {
    Some(MojomSchemeHostPort {
        scheme: String::from_utf8(origin.scheme().to_vec()).ok()?,
        host: String::from_utf8(origin.host().to_vec()).ok()?,
        port: origin.port(),
    })
}

/// `password_manager::CredentialInfo`'s UTF-16 strings, as a mojom string.
fn utf16_to_mojom(value: &[u16]) -> Option<String> {
    String::from_utf16(value).ok()
}

/// The mojom `String` of an optional UTF-16 string.
fn optional_utf16_to_mojom(value: &Option<Vec<u16>>) -> Option<Option<String>> {
    match value {
        Some(text) => utf16_to_mojom(text).map(Some),
        None => Some(None),
    }
}

/// `StructTraits<blink::mojom::CredentialInfoDataView, password_manager::CredentialInfo>`:
/// the mojom value of a credential. `None` when a string cannot be sent.
pub fn credential_info_to_mojom(info: &CredentialInfo) -> Option<mojom::CredentialInfo> {
    Some(mojom::CredentialInfo {
        r#type: credential_type_to_mojom(info.credential_type),
        id: optional_utf16_to_mojom(&info.id)?,
        name: optional_utf16_to_mojom(&info.name)?,
        icon: gurl_to_mojom(&info.icon),
        password: optional_utf16_to_mojom(&info.password)?,
        federation: scheme_host_port_to_mojom(&info.federation)?,
    })
}

/// `StructTraits<blink::mojom::CredentialInfoDataView, password_manager::CredentialInfo>::Read`.
/// `None` when any field is rejected, and then the whole credential is refused.
pub fn credential_info_from_mojom(
    idna: &dyn Idna,
    data: &mojom::CredentialInfo,
) -> Option<CredentialInfo> {
    let federation = scheme_host_port_from_mojom(idna, &data.federation)?;
    let icon = gurl_from_mojom(&data.icon)?;
    Some(CredentialInfo {
        credential_type: credential_type_from_mojom(data.r#type),
        id: data.id.as_ref().map(|s| s.encode_utf16().collect()),
        name: data.name.as_ref().map(|s| s.encode_utf16().collect()),
        icon,
        password: data.password.as_ref().map(|s| s.encode_utf16().collect()),
        federation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An IDNA that does not change hosts, for the ASCII hosts of these tests.
    struct PassThroughIdna;

    impl Idna for PassThroughIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn credential_type_round_trips() {
        for value in [
            CredentialType::Empty,
            CredentialType::Password,
            CredentialType::Federated,
        ] {
            assert_eq!(
                credential_type_from_mojom(credential_type_to_mojom(value)),
                value
            );
        }
    }

    #[test]
    fn manager_error_round_trips() {
        for value in [
            CredentialManagerError::Success,
            CredentialManagerError::PendingRequest,
            CredentialManagerError::PasswordStoreUnavailable,
            CredentialManagerError::Unknown,
        ] {
            assert_eq!(
                credential_manager_error_from_mojom(credential_manager_error_to_mojom(value)),
                value
            );
        }
    }

    #[test]
    fn mediation_requirement_round_trips() {
        for value in [
            CredentialMediationRequirement::Silent,
            CredentialMediationRequirement::Optional,
            CredentialMediationRequirement::Required,
            CredentialMediationRequirement::Conditional,
        ] {
            assert_eq!(
                credential_mediation_requirement_from_mojom(
                    credential_mediation_requirement_to_mojom(value)
                ),
                value
            );
        }
    }

    #[test]
    fn credential_info_round_trips() {
        let info = CredentialInfo {
            credential_type: CredentialType::Password,
            id: Some(utf16("user")),
            name: Some(utf16("User Name")),
            icon: gurl("https://example.com/icon.png"),
            password: Some(utf16("hunter2")),
            federation: SchemeHostPort::default(),
        };
        let sent = credential_info_to_mojom(&info).expect("valid UTF-16 strings are sent");
        assert_eq!(sent.r#type, mojom::CredentialType::PASSWORD);
        assert_eq!(sent.id.as_deref(), Some("user"));
        assert_eq!(sent.icon.url, "https://example.com/icon.png");

        let received = credential_info_from_mojom(&PassThroughIdna, &sent)
            .expect("the sent credential is read back");
        assert_eq!(received.credential_type, CredentialType::Password);
        assert_eq!(received.id, info.id);
        assert_eq!(received.name, info.name);
        assert_eq!(received.password, info.password);
        assert_eq!(received.icon.spec(), info.icon.spec());
    }

    #[test]
    fn credential_info_with_lone_surrogate_is_not_sent() {
        let info = CredentialInfo {
            credential_type: CredentialType::Password,
            id: Some(vec![0xD800]),
            ..CredentialInfo::default()
        };
        assert!(credential_info_to_mojom(&info).is_none());
    }

    #[test]
    fn invalid_url_is_rejected_on_read() {
        let url = MojomUrl {
            url: "http://[::1".to_owned(),
        };
        assert!(gurl_from_mojom(&url).is_none());
        let empty = MojomUrl { url: String::new() };
        assert!(gurl_from_mojom(&empty).is_some_and(|url| url.spec().is_empty()));
    }

    #[test]
    fn invalid_origin_is_rejected_on_read() {
        // A non-empty scheme with no host is not a valid origin.
        let origin = MojomSchemeHostPort {
            scheme: "https".to_owned(),
            host: String::new(),
            port: 0,
        };
        assert!(scheme_host_port_from_mojom(&PassThroughIdna, &origin).is_none());
        // The all-empty origin is accepted as the default value.
        let empty = MojomSchemeHostPort {
            scheme: String::new(),
            host: String::new(),
            port: 0,
        };
        assert!(scheme_host_port_from_mojom(&PassThroughIdna, &empty).is_some());
    }
}
