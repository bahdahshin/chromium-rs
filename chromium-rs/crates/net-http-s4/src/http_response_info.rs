// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_response_info.{h,cc}`.
//!
//! `HttpResponseInfo` is what the cache stores for a response. Its pickle
//! format is read from and written to disk, so the flags, the field order
//! and the version are exact. Damaged input returns `false` and never
//! panics.

use std::collections::BTreeSet;
use std::sync::Arc;

use chromium_base::pickle::{Pickle, PickleIterator};
use chromium_base::time::{Time, TimeDelta};
use net_base_s1::ip_address::{parse_url_hostname_to_address, IPAddress};
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::proxy_server::{PickleReader, PickleWriter, ProxyDeps};
use net_base_s4::auth::AuthChallengeInfo;
use net_dns_s1::resolve_error_info::ResolveErrorInfo;
use net_http_9::http_connection_info::HttpConnectionInfo;
use net_http_s1::http_response_headers::{HttpResponseHeaders, PersistOptions, PERSIST_RAW};
use net_ssl_s1::cert_status_flags::CertStatus;
use net_ssl_s1::ssl_cert_request_info::SSLCertRequestInfo;
use net_ssl_s1::ssl_info::SSLInfo;
use net_ssl_s1::x509_certificate::X509Certificate;

use crate::alternate_protocol_usage::AlternateProtocolUsage;
use crate::http_vary_data::HttpVaryData;
use crate::ssl_connection_status_flags::{
    ssl_connection_status_to_cipher_suite, ssl_connection_status_to_version, SSLVersion,
};

// Keep the names of the flag constants of the C++ file.
pub const RESPONSE_INFO_VERSION: i32 = 3;
pub const RESPONSE_INFO_MINIMUM_VERSION: i32 = 3;
pub const RESPONSE_INFO_VERSION_MASK: i32 = 0xFF;
pub const RESPONSE_INFO_HAS_CERT: i32 = 1 << 8;
pub const RESPONSE_INFO_HAS_SECURITY_BITS: i32 = 1 << 9;
pub const RESPONSE_INFO_HAS_CERT_STATUS: i32 = 1 << 10;
pub const RESPONSE_INFO_HAS_VARY_DATA: i32 = 1 << 11;
pub const RESPONSE_INFO_TRUNCATED: i32 = 1 << 12;
pub const RESPONSE_INFO_WAS_SPDY: i32 = 1 << 13;
pub const RESPONSE_INFO_WAS_ALPN: i32 = 1 << 14;
pub const RESPONSE_INFO_WAS_PROXY: i32 = 1 << 15;
pub const RESPONSE_INFO_HAS_SSL_CONNECTION_STATUS: i32 = 1 << 16;
pub const RESPONSE_INFO_HAS_ALPN_NEGOTIATED_PROTOCOL: i32 = 1 << 17;
pub const RESPONSE_INFO_HAS_CONNECTION_INFO: i32 = 1 << 18;
pub const RESPONSE_INFO_USE_SERVER_HTTP_AUTHENTICATION: i32 = 1 << 19;
pub const RESPONSE_INFO_HAS_SIGNED_CERTIFICATE_TIMESTAMPS: i32 = 1 << 20;
pub const RESPONSE_INFO_UNUSED_SINCE_PREFETCH: i32 = 1 << 21;
pub const RESPONSE_INFO_HAS_KEY_EXCHANGE_GROUP: i32 = 1 << 22;
pub const RESPONSE_INFO_PKP_BYPASSED: i32 = 1 << 23;
pub const RESPONSE_INFO_HAS_STALENESS: i32 = 1 << 24;
pub const RESPONSE_INFO_HAS_PEER_SIGNATURE_ALGORITHM: i32 = 1 << 25;
pub const RESPONSE_INFO_RESTRICTED_PREFETCH: i32 = 1 << 26;
pub const RESPONSE_INFO_HAS_DNS_ALIASES: i32 = 1 << 27;
pub const RESPONSE_INFO_UNUSED_WAS_SINGLE_KEYED_CACHE_ENTRY_UNUSABLE: i32 = 1 << 28;
pub const RESPONSE_INFO_ENCRYPTED_CLIENT_HELLO: i32 = 1 << 29;
pub const RESPONSE_INFO_BROWSER_RUN_ID: i32 = 1 << 30;
pub const RESPONSE_INFO_HAS_EXTRA_FLAGS: i32 = 1 << 31;

pub const RESPONSE_EXTRA_INFO_DID_USE_SHARED_DICTIONARY: i32 = 1;
pub const RESPONSE_EXTRA_INFO_HAS_PROXY_CHAIN: i32 = 1 << 1;
pub const RESPONSE_EXTRA_INFO_HAS_ORIGINAL_RESPONSE_TIME: i32 = 1 << 2;
pub const RESPONSE_EXTRA_INFO_HAS_ENCODED_BODY_SIZE: i32 = 1 << 3;
pub const RESPONSE_EXTRA_INFO_HAS_ZSTD_UNCOMPRESSED_BODY_SIZE: i32 = 1 << 4;
pub const RESPONSE_EXTRA_INFO_WAS_FETCHED_WITHOUT_CREDENTIALS: i32 = 1 << 5;

/// The certificate and SSL services that `HttpResponseInfo` needs. The
/// pickle code calls them. They are not ported here, so the caller supplies
/// them.
pub trait HttpResponseInfoDeps {
    /// The dependencies of `ProxyChain::InitFromPickle`.
    fn proxy_deps(&self) -> &dyn ProxyDeps;

    /// `X509Certificate::CreateFromPickle`. `None` if the data is not a
    /// certificate.
    fn create_certificate_from_pickle(
        &self,
        iter: &mut PickleIterator<'_>,
    ) -> Option<Arc<dyn X509Certificate>>;

    /// `X509Certificate::Persist`.
    fn persist_certificate(&self, cert: &dyn X509Certificate, pickle: &mut Pickle);

    /// `ct::SignedCertificateTimestamp::CreateFromPickle`. Returns true if a
    /// timestamp was read. `HttpResponseInfo` keeps no timestamp, so only the
    /// result matters.
    fn read_signed_certificate_timestamp_from_pickle(&self, iter: &mut PickleIterator<'_>) -> bool;

    /// `SSL_get_cipher_by_value` and `SSL_CIPHER_get_kx_nid(cipher) ==
    /// NID_kx_ecdhe`: true if the cipher suite `cipher_suite` is known and
    /// uses ECDHE key exchange.
    fn cipher_uses_ecdhe_key_exchange(&self, cipher_suite: u16) -> bool;
}

/// `HttpResponseInfo::CacheEntryStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CacheEntryStatus {
    #[default]
    Undefined,
    Other,
    NotInCache,
    Used,
    Validated,
    Updated,
    CantConditionalize,
}

/// `KeyExchangeGroupIsValid`: a key exchange group is only kept for TLS 1.3
/// or for an ECDHE cipher suite.
fn key_exchange_group_is_valid(
    deps: &dyn HttpResponseInfoDeps,
    ssl_connection_status: i32,
) -> bool {
    if ssl_connection_status_to_version(ssl_connection_status) >= SSLVersion::Tls13 {
        return true;
    }
    deps.cipher_uses_ecdhe_key_exchange(ssl_connection_status_to_cipher_suite(
        ssl_connection_status,
    ))
}

/// Adapts a `Pickle` to `PickleWriter`, for `ProxyChain::Persist`.
struct PickleWriterAdapter<'a>(&'a mut Pickle);

impl PickleWriter for PickleWriterAdapter<'_> {
    fn write_int(&mut self, value: i32) {
        self.0.write_int(value);
    }

    fn write_string(&mut self, value: &str) {
        self.0.write_string(value.as_bytes());
    }
}

/// Adapts a `PickleIterator` to `PickleReader`, for `ProxyChain::InitFromPickle`.
/// A string that is not UTF-8 is an error, because `PickleReader` gives a
/// `String`.
struct PickleReaderAdapter<'a, 'b>(&'a mut PickleIterator<'b>);

impl PickleReader for PickleReaderAdapter<'_, '_> {
    fn read_int(&mut self) -> Option<i32> {
        self.0.read_int()
    }

    fn read_length(&mut self) -> Option<usize> {
        self.0.read_length()
    }

    fn read_string(&mut self) -> Option<String> {
        let bytes = self.0.read_string()?;
        String::from_utf8(bytes.to_vec()).ok()
    }
}

/// `net::HttpResponseInfo`: the response data that the cache keeps.
#[derive(Clone, Debug)]
pub struct HttpResponseInfo {
    pub was_cached: bool,
    pub cache_entry_status: CacheEntryStatus,
    pub network_accessed: bool,
    pub was_fetched_via_spdy: bool,
    pub was_alpn_negotiated: bool,
    pub proxy_chain: ProxyChain,
    pub did_use_server_http_auth: bool,
    pub was_fetched_with_credentials: bool,
    pub unused_since_prefetch: bool,
    pub restricted_prefetch: bool,
    pub async_revalidation_requested: bool,
    pub stale_revalidate_timeout: Time,
    pub remote_endpoint: IPEndPoint,
    /// `std::string`, which may hold any bytes.
    pub alpn_negotiated_protocol: Vec<u8>,
    pub alternate_protocol_usage: AlternateProtocolUsage,
    pub connection_info: HttpConnectionInfo,
    pub request_time: Time,
    pub response_time: Time,
    pub original_response_time: Time,
    pub resolve_error_info: ResolveErrorInfo,
    pub auth_challenge: Option<AuthChallengeInfo>,
    pub cert_request_info: Option<Arc<SSLCertRequestInfo>>,
    pub ssl_info: SSLInfo,
    /// `scoped_refptr<HttpResponseHeaders>`. `None` where C++ holds a null
    /// pointer.
    pub headers: Option<Arc<HttpResponseHeaders>>,
    pub vary_data: HttpVaryData,
    /// `base::flat_set<std::string>`: sorted, without duplicates.
    pub dns_aliases: BTreeSet<Vec<u8>>,
    pub did_send_available_dictionary: bool,
    pub did_use_shared_dictionary: bool,
    /// `std::optional<base::ByteSize>`, as the number of bytes (`InBytes()`).
    pub encoded_body_size: Option<i64>,
    /// `std::optional<int64_t>`.
    pub zstd_uncompressed_body_size: Option<i64>,
}

impl Default for HttpResponseInfo {
    /// `HttpResponseInfo::HttpResponseInfo`, with the default member values.
    fn default() -> Self {
        Self {
            was_cached: false,
            cache_entry_status: CacheEntryStatus::Undefined,
            network_accessed: false,
            was_fetched_via_spdy: false,
            was_alpn_negotiated: false,
            proxy_chain: ProxyChain::default(),
            did_use_server_http_auth: false,
            was_fetched_with_credentials: true,
            unused_since_prefetch: false,
            restricted_prefetch: false,
            async_revalidation_requested: false,
            stale_revalidate_timeout: Time::default(),
            remote_endpoint: IPEndPoint::default(),
            alpn_negotiated_protocol: Vec::new(),
            alternate_protocol_usage: AlternateProtocolUsage::UnspecifiedReason,
            connection_info: HttpConnectionInfo::Unknown,
            request_time: Time::default(),
            response_time: Time::default(),
            original_response_time: Time::default(),
            resolve_error_info: ResolveErrorInfo::new(0, false),
            auth_challenge: None,
            cert_request_info: None,
            ssl_info: SSLInfo::default(),
            headers: None,
            vary_data: HttpVaryData::new(),
            dns_aliases: BTreeSet::new(),
            did_send_available_dictionary: false,
            did_use_shared_dictionary: false,
            encoded_body_size: None,
            zstd_uncompressed_body_size: None,
        }
    }
}

impl HttpResponseInfo {
    /// `HttpResponseInfo::InitFromPickle`. Reads the object from `iter`. Sets
    /// `response_truncated` if the entry was truncated. Returns false for a
    /// damaged or unknown entry. The object may be partly changed on failure,
    /// as in C++.
    pub fn init_from_pickle(
        &mut self,
        deps: &dyn HttpResponseInfoDeps,
        mut iter: PickleIterator<'_>,
        response_truncated: &mut bool,
    ) -> bool {
        let iter = &mut iter;
        let Some(flags) = iter.read_int() else {
            return false;
        };
        let mut extra_flags = 0;
        if flags & RESPONSE_INFO_HAS_EXTRA_FLAGS != 0 {
            let Some(value) = iter.read_int() else {
                return false;
            };
            extra_flags = value;
        }
        let version = flags & RESPONSE_INFO_VERSION_MASK;
        if !(RESPONSE_INFO_MINIMUM_VERSION..=RESPONSE_INFO_VERSION).contains(&version) {
            // "unexpected response info version"
            return false;
        }

        let Some(time_val) = iter.read_i64() else {
            return false;
        };
        self.request_time = time_from_internal_value(time_val);
        // Set the status to show cache resurrection.
        self.was_cached = true;

        let Some(time_val) = iter.read_i64() else {
            return false;
        };
        self.response_time = time_from_internal_value(time_val);

        if extra_flags & RESPONSE_EXTRA_INFO_HAS_ORIGINAL_RESPONSE_TIME != 0 {
            let Some(time_val) = iter.read_i64() else {
                return false;
            };
            self.original_response_time = time_from_internal_value(time_val);
        }

        let headers = HttpResponseHeaders::from_pickle_iterator(iter);
        if headers.response_code() == -1 {
            self.headers = Some(Arc::new(headers));
            return false;
        }
        self.headers = Some(Arc::new(headers));

        if flags & RESPONSE_INFO_HAS_CERT != 0 {
            let Some(cert) = deps.create_certificate_from_pickle(iter) else {
                return false;
            };
            self.ssl_info.cert = Some(cert);
        }

        if flags & RESPONSE_INFO_HAS_CERT_STATUS != 0 {
            let Some(cert_status) = iter.read_u32() else {
                return false;
            };
            self.ssl_info.cert_status = cert_status as CertStatus;
        }

        if flags & RESPONSE_INFO_HAS_SECURITY_BITS != 0 {
            // The security bits are read and not kept.
            if iter.read_int().is_none() {
                return false;
            }
        }

        if flags & RESPONSE_INFO_HAS_SSL_CONNECTION_STATUS != 0 {
            let Some(connection_status) = iter.read_int() else {
                return false;
            };
            if ssl_connection_status_to_version(connection_status) == SSLVersion::Ssl3 {
                return false;
            }
            self.ssl_info.connection_status = connection_status;
        }

        if flags & RESPONSE_INFO_HAS_SIGNED_CERTIFICATE_TIMESTAMPS != 0 {
            let Some(num_scts) = iter.read_int() else {
                return false;
            };
            for _ in 0..num_scts {
                // The timestamps are read and not kept, as in C++.
                if !deps.read_signed_certificate_timestamp_from_pickle(iter) {
                    return false;
                }
                if iter.read_u16().is_none() {
                    return false;
                }
            }
        }

        if flags & RESPONSE_INFO_HAS_VARY_DATA != 0 && !self.vary_data.init_from_pickle(iter) {
            return false;
        }

        let Some(socket_address_host) = iter.read_string() else {
            return false;
        };
        let Some(socket_address_port) = iter.read_u16() else {
            return false;
        };
        let mut ip_address = IPAddress::default();
        // A host that is not UTF-8 is not an IP literal, and it is not a
        // hostname that the URL parser accepts either.
        if let Ok(host) = std::str::from_utf8(socket_address_host) {
            if ip_address.assign_from_ip_literal(host)
                || parse_url_hostname_to_address(host, &mut ip_address)
            {
                self.remote_endpoint = IPEndPoint::new(ip_address, socket_address_port, None);
            }
        }

        if flags & RESPONSE_INFO_HAS_ALPN_NEGOTIATED_PROTOCOL != 0 {
            let Some(protocol) = iter.read_string() else {
                return false;
            };
            self.alpn_negotiated_protocol = protocol.to_vec();
        }

        if flags & RESPONSE_INFO_HAS_CONNECTION_INFO != 0 {
            let Some(value) = iter.read_int() else {
                return false;
            };
            if let Some(info) = connection_info_from_value(value) {
                self.connection_info = info;
            }
        }

        if flags & RESPONSE_INFO_HAS_KEY_EXCHANGE_GROUP != 0 {
            let Some(key_exchange_group) = iter.read_int() else {
                return false;
            };
            if key_exchange_group_is_valid(deps, self.ssl_info.connection_status) {
                // The C++ conversion from int to uint16_t keeps the low 16 bits.
                self.ssl_info.key_exchange_group = key_exchange_group as u16;
            }
        }

        if flags & RESPONSE_INFO_HAS_STALENESS != 0 {
            let Some(time_val) = iter.read_i64() else {
                return false;
            };
            self.stale_revalidate_timeout = Time::from_origin(TimeDelta::from_micros(time_val));
        }

        self.was_fetched_via_spdy = flags & RESPONSE_INFO_WAS_SPDY != 0;
        self.was_alpn_negotiated = flags & RESPONSE_INFO_WAS_ALPN != 0;
        *response_truncated = flags & RESPONSE_INFO_TRUNCATED != 0;
        self.did_use_server_http_auth = flags & RESPONSE_INFO_USE_SERVER_HTTP_AUTHENTICATION != 0;
        self.unused_since_prefetch = flags & RESPONSE_INFO_UNUSED_SINCE_PREFETCH != 0;
        self.restricted_prefetch = flags & RESPONSE_INFO_RESTRICTED_PREFETCH != 0;
        self.ssl_info.pkp_bypassed = flags & RESPONSE_INFO_PKP_BYPASSED != 0;

        if flags & RESPONSE_INFO_HAS_PEER_SIGNATURE_ALGORITHM != 0 {
            let Some(peer_signature_algorithm) = iter.read_int() else {
                return false;
            };
            let Ok(algorithm) = u16::try_from(peer_signature_algorithm) else {
                return false;
            };
            self.ssl_info.peer_signature_algorithm = algorithm;
        }

        if flags & RESPONSE_INFO_HAS_DNS_ALIASES != 0 {
            let Some(num_aliases) = iter.read_int() else {
                return false;
            };
            if num_aliases < 0 {
                return false;
            }
            let mut aliases = BTreeSet::new();
            for _ in 0..num_aliases {
                let Some(alias) = iter.read_string() else {
                    return false;
                };
                aliases.insert(alias.to_vec());
            }
            self.dns_aliases = aliases;
        }

        self.ssl_info.encrypted_client_hello = flags & RESPONSE_INFO_ENCRYPTED_CLIENT_HELLO != 0;

        if flags & RESPONSE_INFO_BROWSER_RUN_ID != 0 && iter.read_i64().is_none() {
            return false;
        }

        self.did_use_shared_dictionary = false;

        if extra_flags & RESPONSE_EXTRA_INFO_HAS_PROXY_CHAIN != 0 {
            let mut reader = PickleReaderAdapter(iter);
            let Some(chain) = ProxyChain::init_from_pickle(deps.proxy_deps(), &mut reader) else {
                return false;
            };
            self.proxy_chain = chain;
        }

        if extra_flags & RESPONSE_EXTRA_INFO_HAS_ENCODED_BODY_SIZE != 0 {
            let Some(size) = iter.read_i64() else {
                return false;
            };
            if size >= 0 {
                self.encoded_body_size = Some(size);
            }
        }

        if extra_flags & RESPONSE_EXTRA_INFO_HAS_ZSTD_UNCOMPRESSED_BODY_SIZE != 0 {
            // Malformed entries are refused, not silently changed.
            let Some(size) = iter.read_i64() else {
                return false;
            };
            if size < 0 {
                return false;
            }
            self.zstd_uncompressed_body_size = Some(size);
        }

        self.was_fetched_with_credentials =
            extra_flags & RESPONSE_EXTRA_INFO_WAS_FETCHED_WITHOUT_CREDENTIALS == 0;
        true
    }

    /// `MakePickle`.
    pub fn make_pickle(
        &self,
        deps: &dyn HttpResponseInfoDeps,
        skip_transient_headers: bool,
        response_truncated: bool,
    ) -> Pickle {
        let signed_body_size = self.encoded_body_size;
        self.make_pickle_impl(
            deps,
            skip_transient_headers,
            response_truncated,
            signed_body_size,
        )
    }

    /// `MakePickleWithSignedBodySizeForTesting`: writes `signed_body_size`
    /// instead of the encoded body size.
    pub fn make_pickle_with_signed_body_size_for_testing(
        &self,
        deps: &dyn HttpResponseInfoDeps,
        skip_transient_headers: bool,
        response_truncated: bool,
        signed_body_size: i64,
    ) -> Pickle {
        self.make_pickle_impl(
            deps,
            skip_transient_headers,
            response_truncated,
            Some(signed_body_size),
        )
    }

    /// `MakePickleImpl`.
    fn make_pickle_impl(
        &self,
        deps: &dyn HttpResponseInfoDeps,
        skip_transient_headers: bool,
        response_truncated: bool,
        signed_body_size: Option<i64>,
    ) -> Pickle {
        let mut pickle = Pickle::new();
        let mut flags = RESPONSE_INFO_VERSION;
        let mut extra_flags = 0;

        if self.ssl_info.is_valid() {
            flags |= RESPONSE_INFO_HAS_CERT;
            flags |= RESPONSE_INFO_HAS_CERT_STATUS;
            if self.ssl_info.key_exchange_group != 0 {
                flags |= RESPONSE_INFO_HAS_KEY_EXCHANGE_GROUP;
            }
            if self.ssl_info.connection_status != 0 {
                flags |= RESPONSE_INFO_HAS_SSL_CONNECTION_STATUS;
            }
            if self.ssl_info.peer_signature_algorithm != 0 {
                flags |= RESPONSE_INFO_HAS_PEER_SIGNATURE_ALGORITHM;
            }
        }
        if self.vary_data.is_valid() {
            flags |= RESPONSE_INFO_HAS_VARY_DATA;
        }
        if response_truncated {
            flags |= RESPONSE_INFO_TRUNCATED;
        }
        if self.was_fetched_via_spdy {
            flags |= RESPONSE_INFO_WAS_SPDY;
        }
        if self.was_alpn_negotiated {
            flags |= RESPONSE_INFO_WAS_ALPN;
            flags |= RESPONSE_INFO_HAS_ALPN_NEGOTIATED_PROTOCOL;
        }
        if self.connection_info != HttpConnectionInfo::Unknown {
            flags |= RESPONSE_INFO_HAS_CONNECTION_INFO;
        }
        if self.did_use_server_http_auth {
            flags |= RESPONSE_INFO_USE_SERVER_HTTP_AUTHENTICATION;
        }
        if self.unused_since_prefetch {
            flags |= RESPONSE_INFO_UNUSED_SINCE_PREFETCH;
        }
        if self.restricted_prefetch {
            flags |= RESPONSE_INFO_RESTRICTED_PREFETCH;
        }
        if self.ssl_info.pkp_bypassed {
            flags |= RESPONSE_INFO_PKP_BYPASSED;
        }
        if !self.stale_revalidate_timeout.is_null() {
            flags |= RESPONSE_INFO_HAS_STALENESS;
        }
        if !self.dns_aliases.is_empty() {
            flags |= RESPONSE_INFO_HAS_DNS_ALIASES;
        }
        if self.ssl_info.encrypted_client_hello {
            flags |= RESPONSE_INFO_ENCRYPTED_CLIENT_HELLO;
        }

        if self.proxy_chain.is_valid() {
            extra_flags |= RESPONSE_EXTRA_INFO_HAS_PROXY_CHAIN;
        }
        if signed_body_size.is_some() {
            extra_flags |= RESPONSE_EXTRA_INFO_HAS_ENCODED_BODY_SIZE;
        }
        if self.zstd_uncompressed_body_size.is_some() {
            extra_flags |= RESPONSE_EXTRA_INFO_HAS_ZSTD_UNCOMPRESSED_BODY_SIZE;
        }
        if !self.was_fetched_with_credentials {
            extra_flags |= RESPONSE_EXTRA_INFO_WAS_FETCHED_WITHOUT_CREDENTIALS;
        }
        extra_flags |= RESPONSE_EXTRA_INFO_HAS_ORIGINAL_RESPONSE_TIME;
        flags |= RESPONSE_INFO_HAS_EXTRA_FLAGS;

        pickle.write_int(flags);
        pickle.write_int(extra_flags);
        pickle.write_i64(time_to_internal_value(self.request_time));
        pickle.write_i64(time_to_internal_value(self.response_time));
        pickle.write_i64(time_to_internal_value(self.original_response_time));

        let persist_options: PersistOptions = if skip_transient_headers {
            // PERSIST_SANS_COOKIES | PERSIST_SANS_CHALLENGES |
            // PERSIST_SANS_HOP_BY_HOP | PERSIST_SANS_NON_CACHEABLE |
            // PERSIST_SANS_RANGES | PERSIST_SANS_SECURITY_STATE
            net_http_s1::http_response_headers::PERSIST_SANS_COOKIES
                | net_http_s1::http_response_headers::PERSIST_SANS_CHALLENGES
                | net_http_s1::http_response_headers::PERSIST_SANS_HOP_BY_HOP
                | net_http_s1::http_response_headers::PERSIST_SANS_NON_CACHEABLE
                | net_http_s1::http_response_headers::PERSIST_SANS_RANGES
                | net_http_s1::http_response_headers::PERSIST_SANS_SECURITY_STATE
        } else {
            PERSIST_RAW
        };
        match &self.headers {
            Some(headers) => headers.persist(&mut pickle, persist_options),
            // C++ dereferences a null `headers` here, which is a crash. This
            // port writes an empty raw header block, which cannot be read back.
            None => pickle.write_string(b""),
        }

        if self.ssl_info.is_valid() {
            if let Some(cert) = &self.ssl_info.cert {
                deps.persist_certificate(cert.as_ref(), &mut pickle);
            }
            pickle.write_u32(self.ssl_info.cert_status);
            if self.ssl_info.connection_status != 0 {
                pickle.write_int(self.ssl_info.connection_status);
            }
        }

        if self.vary_data.is_valid() {
            self.vary_data.persist(&mut pickle);
        }

        pickle.write_string(self.remote_endpoint.to_string_without_port().as_bytes());
        pickle.write_u16(self.remote_endpoint.port());

        if self.was_alpn_negotiated {
            pickle.write_string(&self.alpn_negotiated_protocol);
        }

        if self.connection_info != HttpConnectionInfo::Unknown {
            pickle.write_int(self.connection_info as i32);
        }

        if self.ssl_info.is_valid() && self.ssl_info.key_exchange_group != 0 {
            pickle.write_int(i32::from(self.ssl_info.key_exchange_group));
        }

        if flags & RESPONSE_INFO_HAS_STALENESS != 0 {
            pickle.write_i64(self.stale_revalidate_timeout.since_origin().in_micros());
        }

        if self.ssl_info.is_valid() && self.ssl_info.peer_signature_algorithm != 0 {
            pickle.write_int(i32::from(self.ssl_info.peer_signature_algorithm));
        }

        if !self.dns_aliases.is_empty() {
            // The count is written as `int`, as in C++.
            pickle.write_int(self.dns_aliases.len() as i32);
            for alias in &self.dns_aliases {
                pickle.write_string(alias);
            }
        }

        if self.proxy_chain.is_valid() {
            let mut writer = PickleWriterAdapter(&mut pickle);
            self.proxy_chain.persist(&mut writer);
        }

        if let Some(size) = signed_body_size {
            pickle.write_i64(size);
        }

        if let Some(size) = self.zstd_uncompressed_body_size {
            pickle.write_i64(size);
        }

        pickle
    }

    /// `DidUseQuic`: true for the QUIC connection kinds.
    pub fn did_use_quic(&self) -> bool {
        !matches!(
            self.connection_info,
            HttpConnectionInfo::Unknown
                | HttpConnectionInfo::Http11
                | HttpConnectionInfo::DeprecatedSpdy2
                | HttpConnectionInfo::DeprecatedSpdy3
                | HttpConnectionInfo::Http2
                | HttpConnectionInfo::DeprecatedHttp2_14
                | HttpConnectionInfo::DeprecatedHttp2_15
                | HttpConnectionInfo::Http09
                | HttpConnectionInfo::Http10
        )
    }

    /// `WasFetchedViaProxy`.
    pub fn was_fetched_via_proxy(&self) -> bool {
        self.proxy_chain.is_valid() && !self.proxy_chain.is_direct()
    }
}

/// `base::Time::FromInternalValue`.
fn time_from_internal_value(value: i64) -> Time {
    Time::from_origin(TimeDelta::from_micros(value))
}

/// `base::Time::ToInternalValue`.
fn time_to_internal_value(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// The `HttpConnectionInfo` with the value `value`, for the values that
/// `HttpResponseInfo::InitFromPickle` accepts (`0 < value <= kMaxValue`).
/// `None` for other values, where C++ keeps the old value.
pub fn connection_info_from_value(value: i32) -> Option<HttpConnectionInfo> {
    Some(match value {
        1 => HttpConnectionInfo::Http11,
        2 => HttpConnectionInfo::DeprecatedSpdy2,
        3 => HttpConnectionInfo::DeprecatedSpdy3,
        4 => HttpConnectionInfo::Http2,
        5 => HttpConnectionInfo::QuicUnknownVersion,
        6 => HttpConnectionInfo::DeprecatedHttp2_14,
        7 => HttpConnectionInfo::DeprecatedHttp2_15,
        8 => HttpConnectionInfo::Http09,
        9 => HttpConnectionInfo::Http10,
        10 => HttpConnectionInfo::Quic32,
        11 => HttpConnectionInfo::Quic33,
        12 => HttpConnectionInfo::Quic34,
        13 => HttpConnectionInfo::Quic35,
        14 => HttpConnectionInfo::Quic36,
        15 => HttpConnectionInfo::Quic37,
        16 => HttpConnectionInfo::Quic38,
        17 => HttpConnectionInfo::Quic39,
        18 => HttpConnectionInfo::Quic40,
        19 => HttpConnectionInfo::Quic41,
        20 => HttpConnectionInfo::Quic42,
        21 => HttpConnectionInfo::Quic43,
        22 => HttpConnectionInfo::QuicQ099,
        23 => HttpConnectionInfo::Quic44,
        24 => HttpConnectionInfo::Quic45,
        25 => HttpConnectionInfo::Quic46,
        26 => HttpConnectionInfo::Quic47,
        27 => HttpConnectionInfo::Quic999,
        28 => HttpConnectionInfo::QuicQ048,
        29 => HttpConnectionInfo::QuicQ049,
        30 => HttpConnectionInfo::QuicQ050,
        31 => HttpConnectionInfo::QuicT048,
        32 => HttpConnectionInfo::QuicT049,
        33 => HttpConnectionInfo::QuicT050,
        34 => HttpConnectionInfo::QuicT099,
        35 => HttpConnectionInfo::QuicDraft25,
        36 => HttpConnectionInfo::QuicDraft27,
        37 => HttpConnectionInfo::QuicDraft28,
        38 => HttpConnectionInfo::QuicDraft29,
        39 => HttpConnectionInfo::QuicT051,
        40 => HttpConnectionInfo::QuicRfcV1,
        41 => HttpConnectionInfo::DeprecatedQuic2Draft1,
        42 => HttpConnectionInfo::Quic2Draft8,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
