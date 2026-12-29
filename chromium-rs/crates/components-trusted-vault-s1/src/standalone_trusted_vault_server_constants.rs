// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/standalone_trusted_vault_server_constants.h`
//! and `.cc`: the URLs of the standalone trusted vault server.

use std::collections::BTreeSet;

use chromium_base::strings::base64url_encode;
use chromium_proto::components::trusted_vault::proto::vault::SecurityDomainMember_MemberType;
use net_base_s1::url_util::append_query_parameter;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

use crate::trusted_vault_server_constants::{get_security_domain_name, SecurityDomainId};

/// `kUnknownConstantKeyVersion`.
pub const UNKNOWN_CONSTANT_KEY_VERSION: i32 = 0;
/// `kSecurityDomainPathPrefix`.
pub const SECURITY_DOMAIN_PATH_PREFIX: &str = "users/me/securitydomains/";
/// `kSecurityDomainMemberNamePrefix`.
pub const SECURITY_DOMAIN_MEMBER_NAME_PREFIX: &str = "users/me/members/";
/// `kProductKeysPath`.
pub const PRODUCT_KEYS_PATH: &str = "users/me/productKeys";
/// `kJoinSecurityDomainsErrorDetailTypeURL`.
pub const JOIN_SECURITY_DOMAINS_ERROR_DETAIL_TYPE_URL: &str =
    "type.googleapis.com/google.internal.identity.securitydomain.v1.JoinSecurityDomainErrorDetail";
/// `kQueryParameterAlternateOutputKey`.
pub const QUERY_PARAMETER_ALTERNATE_OUTPUT_KEY: &str = "alt";
/// `kQueryParameterAlternateOutputProto`.
pub const QUERY_PARAMETER_ALTERNATE_OUTPUT_PROTO: &str = "proto";

/// `GetConstantTrustedVaultKey`: the key used before enrollment, 16 zero bytes.
pub fn get_constant_trusted_vault_key() -> Vec<u8> {
    vec![0; 16]
}

/// `GURL(spec)` of the C++ code: the URL of `spec`, or an invalid URL.
fn url_from_spec(spec: &str) -> GURL {
    gurl(spec)
}

/// The spec of `url`. A canonical GURL spec is ASCII.
fn spec_of(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// `net::AppendQueryParameter` with the URL parser as the URL functions.
fn append_param(url: &GURL, name: &str, value: &str) -> GURL {
    append_query_parameter(&Url::default(), url, name, value)
}

/// `GetListSecurityDomainMembersURL`.
pub fn get_list_security_domain_members_url(
    server_url: &GURL,
    security_domain_filter: &BTreeSet<SecurityDomainId>,
    member_filter: &BTreeSet<SecurityDomainMember_MemberType>,
    next_page_token: Option<&str>,
    force_strong_read: bool,
) -> GURL {
    // View three is `SECURITY_DOMAIN_MEMBER_METADATA`.
    let mut request_url = url_from_spec(&format!(
        "{}{}?view=3",
        spec_of(server_url),
        SECURITY_DOMAIN_MEMBER_NAME_PREFIX
    ));
    if force_strong_read {
        // Requests a strong (consistent) read from the backend database, so
        // that the membership list is up to date.
        request_url = append_param(&request_url, "request_header.force_master_read", "true");
    }
    for security_domain in security_domain_filter {
        request_url = append_param(
            &request_url,
            "include_security_domains",
            &get_security_domain_path(*security_domain),
        );
    }
    for member_type in member_filter {
        request_url = append_param(
            &request_url,
            "include_member_types",
            &member_type.0.to_string(),
        );
    }
    if let Some(token) = next_page_token {
        request_url = append_param(&request_url, "page_token", token);
    }
    request_url
}

/// `GetGetSecurityDomainMemberURL`.
pub fn get_get_security_domain_member_url(server_url: &GURL, public_key: &[u8]) -> GURL {
    let encoded_public_key = base64url_encode(public_key, false);
    url_from_spec(&format!(
        "{}{}{}?view=2&request_header.force_master_read=true",
        spec_of(server_url),
        SECURITY_DOMAIN_MEMBER_NAME_PREFIX,
        encoded_public_key
    ))
}

/// `GetGetSecurityDomainURL`.
pub fn get_get_security_domain_url(server_url: &GURL, security_domain: SecurityDomainId) -> GURL {
    url_from_spec(&format!(
        "{}{}?view=2",
        spec_of(server_url),
        get_security_domain_path(security_domain)
    ))
}

/// `GetJoinSecurityDomainURL`.
pub fn get_join_security_domain_url(server_url: &GURL, security_domain: SecurityDomainId) -> GURL {
    url_from_spec(&format!(
        "{}{}:join",
        spec_of(server_url),
        get_security_domain_path(security_domain)
    ))
}

/// `GetDownloadGaiaPasswordPublicKeyURL`. The server URL must end with a
/// slash, which is removed for the method name.
///
/// # Panics
///
/// Panics if `server_url` does not end with `/` or is only that slash, as the
/// C++ `CHECK`s do.
pub fn get_download_gaia_password_public_key_url(server_url: &GURL) -> GURL {
    let mut service_url_spec = spec_of(server_url);
    assert!(service_url_spec.ends_with('/'));
    service_url_spec.pop();
    assert!(!service_url_spec.is_empty());
    url_from_spec(&format!(
        "{service_url_spec}:getCurrentGaiaPasswordEncryptionKeyData"
    ))
}

/// `GetRotateSharedKeyURL`.
pub fn get_rotate_shared_key_url(server_url: &GURL, security_domain: SecurityDomainId) -> GURL {
    url_from_spec(&format!(
        "{}{}:rotateSharedKey",
        spec_of(server_url),
        get_security_domain_path(security_domain)
    ))
}

/// `GetListProductKeysURL`. If `product_name` is set, it must be non-empty.
///
/// # Panics
///
/// Panics if `product_name` is set and empty, as the C++ `CHECK` does.
pub fn get_list_product_keys_url(server_url: &GURL, product_name: Option<&str>) -> GURL {
    assert!(product_name.is_none_or(|name| !name.is_empty()));
    let mut request_url = url_from_spec(&format!("{}{}", spec_of(server_url), PRODUCT_KEYS_PATH));
    if let Some(name) = product_name {
        request_url = append_param(&request_url, "key_filter.product_name", name);
    }
    request_url
}

/// `GetStoreProductKeyURL`.
pub fn get_store_product_key_url(server_url: &GURL) -> GURL {
    url_from_spec(&format!(
        "{}{}:store",
        spec_of(server_url),
        PRODUCT_KEYS_PATH
    ))
}

/// Adds `alt=proto` to a URL, as the production code does for every request.
fn with_alternate_proto_output(url: &GURL) -> GURL {
    append_param(
        url,
        QUERY_PARAMETER_ALTERNATE_OUTPUT_KEY,
        QUERY_PARAMETER_ALTERNATE_OUTPUT_PROTO,
    )
}

/// `GetFullListSecurityDomainMembersURLForTesting`: the list URL with the
/// alternate proto output.
pub fn get_full_list_security_domain_members_url_for_testing(
    server_url: &GURL,
    security_domain_filter: &BTreeSet<SecurityDomainId>,
    member_filter: &BTreeSet<SecurityDomainMember_MemberType>,
    next_page_token: Option<&str>,
    force_strong_read: bool,
) -> GURL {
    with_alternate_proto_output(&get_list_security_domain_members_url(
        server_url,
        security_domain_filter,
        member_filter,
        next_page_token,
        force_strong_read,
    ))
}

/// `GetFullJoinSecurityDomainsURLForTesting`.
pub fn get_full_join_security_domains_url_for_testing(
    server_url: &GURL,
    security_domain: SecurityDomainId,
) -> GURL {
    with_alternate_proto_output(&get_join_security_domain_url(server_url, security_domain))
}

/// `GetFullGetSecurityDomainMemberURLForTesting`.
pub fn get_full_get_security_domain_member_url_for_testing(
    server_url: &GURL,
    public_key: &[u8],
) -> GURL {
    with_alternate_proto_output(&get_get_security_domain_member_url(server_url, public_key))
}

/// `GetFullGetSecurityDomainURLForTesting`.
pub fn get_full_get_security_domain_url_for_testing(
    server_url: &GURL,
    security_domain: SecurityDomainId,
) -> GURL {
    with_alternate_proto_output(&get_get_security_domain_url(server_url, security_domain))
}

/// `GetFullDownloadGaiaPasswordPublicKeyURLForTesting`.
///
/// # Panics
///
/// Panics as [`get_download_gaia_password_public_key_url`] does.
pub fn get_full_download_gaia_password_public_key_url_for_testing(server_url: &GURL) -> GURL {
    with_alternate_proto_output(&get_download_gaia_password_public_key_url(server_url))
}

/// `GetFullRotateSharedKeyURLForTesting`.
pub fn get_full_rotate_shared_key_url_for_testing(
    server_url: &GURL,
    security_domain: SecurityDomainId,
) -> GURL {
    with_alternate_proto_output(&get_rotate_shared_key_url(server_url, security_domain))
}

/// `GetFullListProductKeysURLForTesting`.
///
/// # Panics
///
/// Panics as [`get_list_product_keys_url`] does.
pub fn get_full_list_product_keys_url_for_testing(
    server_url: &GURL,
    product_name: Option<&str>,
) -> GURL {
    with_alternate_proto_output(&get_list_product_keys_url(server_url, product_name))
}

/// `GetFullStoreProductKeyURLForTesting`.
pub fn get_full_store_product_key_url_for_testing(server_url: &GURL) -> GURL {
    with_alternate_proto_output(&get_store_product_key_url(server_url))
}

/// `GetSecurityDomainPath`: the path of a security domain on the server.
pub fn get_security_domain_path(domain: SecurityDomainId) -> String {
    format!(
        "{}{}",
        SECURITY_DOMAIN_PATH_PREFIX,
        get_security_domain_name(domain)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_url() -> GURL {
        gurl("https://example.com/v1/")
    }

    fn members(
        values: &[SecurityDomainMember_MemberType],
    ) -> BTreeSet<SecurityDomainMember_MemberType> {
        values.iter().copied().collect()
    }

    fn domains(values: &[SecurityDomainId]) -> BTreeSet<SecurityDomainId> {
        values.iter().copied().collect()
    }

    #[test]
    fn should_get_get_security_domain_member_url() {
        // Arbitrary P-256 public key in uncompressed form, 65 bytes.
        let public_key: Vec<u8> = vec![
            0x04, 0xF2, 0x4C, 0x45, 0xBA, 0xF4, 0xF8, 0x6C, 0xF9, 0x73, 0xCE, 0x75, 0x0C, 0xC9,
            0xD4, 0x0F, 0x4A, 0x53, 0xB7, 0x85, 0x46, 0x41, 0xFB, 0x31, 0x17, 0x0F, 0xEB, 0x0B,
            0x45, 0xE4, 0x29, 0x69, 0x9B, 0xB2, 0x07, 0x12, 0xC1, 0x09, 0x3D, 0xEF, 0xBB, 0x57,
            0xDC, 0x56, 0x12, 0x29, 0xF2, 0x73, 0xE1, 0xC5, 0x99, 0x1C, 0x49, 0x3A, 0xA2, 0x30,
            0xF9, 0xBA, 0x3B, 0xB1, 0x83, 0xCF, 0x1B, 0x5D, 0xE8,
        ];
        // The C++ test compares the length with SecureBoxKeyPair's public key
        // length. That class is not ported here, so the length is written out.
        assert_eq!(public_key.len(), 65);
        // Production code (TrustedVaultRequest::CreateURLLoader) appends
        // &alt=proto to the URL.
        assert_eq!(
            spec_of(&get_get_security_domain_member_url(
                &test_url(),
                &public_key
            )),
            "https://example.com/v1/users/me/members/\
             BPJMRbr0-Gz5c851DMnUD0pTt4VGQfsxFw_\
             rC0XkKWmbsgcSwQk977tX3FYSKfJz4cWZHEk6ojD5ujuxg88bXeg\
             ?view=2&request_header.force_master_read=true"
        );
    }

    #[test]
    fn should_get_list_security_domain_members_url() {
        let physical = members(&[SecurityDomainMember_MemberType::MEMBER_TYPE_PHYSICAL_DEVICE]);
        assert_eq!(
            spec_of(&get_list_security_domain_members_url(
                &test_url(),
                &domains(&[SecurityDomainId::ChromeSync]),
                &physical,
                None,
                false,
            )),
            "https://example.com/v1/users/me/members/?view=3\
             &include_security_domains=users%2Fme%2Fsecuritydomains%2Fchromesync\
             &include_member_types=1"
        );
        assert_eq!(
            spec_of(&get_list_security_domain_members_url(
                &test_url(),
                &domains(&[SecurityDomainId::ChromeSync]),
                &physical,
                Some("token123"),
                false,
            )),
            "https://example.com/v1/users/me/members/?view=3\
             &include_security_domains=users%2Fme%2Fsecuritydomains%2Fchromesync\
             &include_member_types=1\
             &page_token=token123"
        );
    }

    #[test]
    fn should_get_full_list_security_domain_members_url_for_testing() {
        let physical = members(&[SecurityDomainMember_MemberType::MEMBER_TYPE_PHYSICAL_DEVICE]);
        assert_eq!(
            spec_of(&get_full_list_security_domain_members_url_for_testing(
                &test_url(),
                &domains(&[SecurityDomainId::ChromeSync]),
                &physical,
                Some("token123"),
                false,
            )),
            "https://example.com/v1/users/me/members/?view=3\
             &include_security_domains=users%2Fme%2Fsecuritydomains%2Fchromesync\
             &include_member_types=1\
             &page_token=token123\
             &alt=proto"
        );
    }

    #[test]
    fn should_get_list_security_domain_members_url_with_force_strong_read() {
        let chrome_sync = domains(&[SecurityDomainId::ChromeSync]);
        let no_members = members(&[]);
        assert_eq!(
            spec_of(&get_list_security_domain_members_url(
                &test_url(),
                &chrome_sync,
                &no_members,
                None,
                false,
            )),
            "https://example.com/v1/users/me/members/?view=3\
             &include_security_domains=users%2Fme%2Fsecuritydomains%2Fchromesync"
        );
        assert_eq!(
            spec_of(&get_list_security_domain_members_url(
                &test_url(),
                &chrome_sync,
                &no_members,
                None,
                true,
            )),
            "https://example.com/v1/users/me/members/?view=3\
             &request_header.force_master_read=true\
             &include_security_domains=users%2Fme%2Fsecuritydomains%2Fchromesync"
        );
        let physical = members(&[SecurityDomainMember_MemberType::MEMBER_TYPE_PHYSICAL_DEVICE]);
        assert_eq!(
            spec_of(&get_list_security_domain_members_url(
                &test_url(),
                &chrome_sync,
                &physical,
                Some("token123"),
                true,
            )),
            "https://example.com/v1/users/me/members/?view=3\
             &request_header.force_master_read=true\
             &include_security_domains=users%2Fme%2Fsecuritydomains%2Fchromesync\
             &include_member_types=1\
             &page_token=token123"
        );
    }

    #[test]
    fn should_get_download_gaia_password_public_key_url() {
        assert_eq!(
            spec_of(&get_download_gaia_password_public_key_url(&test_url())),
            "https://example.com/v1:getCurrentGaiaPasswordEncryptionKeyData"
        );
    }

    #[test]
    fn should_get_full_download_gaia_password_public_key_url_for_testing() {
        assert_eq!(
            spec_of(&get_full_download_gaia_password_public_key_url_for_testing(
                &test_url()
            )),
            "https://example.com/v1:getCurrentGaiaPasswordEncryptionKeyData?alt=proto"
        );
    }

    #[test]
    fn should_get_list_product_keys_url() {
        assert_eq!(
            spec_of(&get_list_product_keys_url(&test_url(), None)),
            "https://example.com/v1/users/me/productKeys"
        );
        assert_eq!(
            spec_of(&get_list_product_keys_url(
                &test_url(),
                Some("test_product")
            )),
            "https://example.com/v1/users/me/productKeys?key_filter.product_name=test_product"
        );
    }

    #[test]
    fn should_get_full_list_product_keys_url_for_testing() {
        assert_eq!(
            spec_of(&get_full_list_product_keys_url_for_testing(
                &test_url(),
                None
            )),
            "https://example.com/v1/users/me/productKeys?alt=proto"
        );
        assert_eq!(
            spec_of(&get_full_list_product_keys_url_for_testing(
                &test_url(),
                Some("test_product")
            )),
            "https://example.com/v1/users/me/productKeys?key_filter.product_name=test_product&alt=proto"
        );
    }

    #[test]
    fn should_get_store_product_key_url() {
        assert_eq!(
            spec_of(&get_store_product_key_url(&test_url())),
            "https://example.com/v1/users/me/productKeys:store"
        );
        assert_eq!(
            spec_of(&get_full_store_product_key_url_for_testing(&test_url())),
            "https://example.com/v1/users/me/productKeys:store?alt=proto"
        );
    }

    #[test]
    fn get_constant_trusted_vault_key_is_16_zero_bytes() {
        assert_eq!(get_constant_trusted_vault_key(), vec![0; 16]);
    }

    #[test]
    fn get_security_domain_path_test() {
        assert_eq!(
            get_security_domain_path(SecurityDomainId::ChromeSync),
            "users/me/securitydomains/chromesync"
        );
        assert_eq!(
            get_security_domain_path(SecurityDomainId::Passkeys),
            "users/me/securitydomains/hw_protected"
        );
    }
}
