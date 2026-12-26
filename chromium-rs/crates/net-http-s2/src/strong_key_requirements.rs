// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/strong_key_requirements.h` and `.cc`: hosts in the
//! preloaded list must be served with strong public keys.
//!
//! The C++ code keeps the override of the preloaded list in process-wide
//! atomics. Here the overrides are fields of [`StrongKeyRequirements`], which is
//! passed in, so that no state is shared between threads.
//!
//! Parsing a public key is BoringSSL and ASN.1 work, so it is taken as a trait,
//! [`CertificateKeyParser`]. The generated preload data and its build time are
//! taken as [`PreloadedStrongKeysBuild`].

use chromium_base::time::Time;
use net_base_s1::url_util::is_canonicalized_host_compliant;
use net_ssl_s1::x509_certificate::{CryptoBuffer, X509Certificate};

/// The kinds of public key that matter here, from `EVP_PKEY_id` and friends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublicKeyType {
    /// `EVP_PKEY_RSA`, with `EVP_PKEY_bits` as the modulus length.
    Rsa { modulus_bits: u32 },
    /// `EVP_PKEY_EC`, with the curve.
    Ec { curve: EcCurve },
    /// `EVP_PKEY_ML_DSA_44`.
    MlDsa44,
    /// `EVP_PKEY_ML_DSA_65`.
    MlDsa65,
    /// `EVP_PKEY_ML_DSA_87`.
    MlDsa87,
    /// Any other key type.
    Other,
}

/// The elliptic curves of an EC key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EcCurve {
    /// `NID_secp384r1`.
    Secp384r1,
    /// `NID_secp521r1`.
    Secp521r1,
    /// Any other curve.
    Other,
}

/// The parts of BoringSSL and `net/cert/asn1_util` that this code uses.
pub trait CertificateKeyParser: Send + Sync {
    /// `asn1::ExtractSPKIFromDERCert`: the SubjectPublicKeyInfo of a DER
    /// certificate, or `None` if it cannot be read.
    fn extract_spki_from_der_cert<'a>(&self, cert_der: &'a [u8]) -> Option<&'a [u8]>;

    /// `bssl::ParsePublicKey`, reduced to the [`PublicKeyType`]. `None` if the
    /// SubjectPublicKeyInfo cannot be parsed.
    fn parse_public_key(&self, spki: &[u8]) -> Option<PublicKeyType>;
}

/// One host of the preloaded strong keys list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreloadedStrongKeysEntry {
    /// Whether subdomains of the host must also use strong keys.
    pub include_subdomains: bool,
}

/// `PreloadedStrongKeysSource`: the generated list. It is looked up by exact
/// host name, one host at a time.
pub trait PreloadedStrongKeysSource: Send + Sync {
    /// The entry for `host`, which is in canonical lowercase form.
    fn find_host(&self, host: &str) -> Option<PreloadedStrongKeysEntry>;
}

/// The generated data that the C++ code gets from its build:
/// `GetPreloadedStrongKeysBuildTime()` and `GetCompiledPreloadedStrongKeysSource()`.
pub trait PreloadedStrongKeysBuild: Send + Sync {
    /// When the preloaded list was built.
    fn build_time(&self) -> Time;

    /// The compiled-in list, or `None` if there is none.
    fn compiled_source(&self) -> Option<&dyn PreloadedStrongKeysSource>;
}

/// `IsStrongPublicKey`. RSA keys need at least 3072 bits. EC keys must use
/// P-384 or P-521. ML-DSA keys of any size are strong.
pub fn is_strong_public_key(public_key: &PublicKeyType) -> bool {
    match *public_key {
        PublicKeyType::Rsa { modulus_bits } => modulus_bits >= 3072,
        PublicKeyType::Ec { curve } => curve == EcCurve::Secp384r1 || curve == EcCurve::Secp521r1,
        PublicKeyType::MlDsa44 | PublicKeyType::MlDsa65 | PublicKeyType::MlDsa87 => true,
        PublicKeyType::Other => false,
    }
}

/// `NormalizeHost`: lowercases `host` and removes the trailing dots. Returns the
/// empty string if the host is not a compliant hostname, or is only dots.
fn normalize_host(host: &str) -> String {
    let lowered_host = host.to_ascii_lowercase();
    if !is_canonicalized_host_compliant(&lowered_host) {
        return String::new();
    }
    match lowered_host.rfind(|c: char| c != '.') {
        None => String::new(),
        // A byte index at a char boundary: `rfind` returns the start of a char,
        // and the length of the char is added to keep the char.
        Some(index) => {
            let end = index
                + lowered_host[index..]
                    .chars()
                    .next()
                    .map_or(0, char::len_utf8);
            lowered_host[..end].to_string()
        }
    }
}

/// Where the strong keys list comes from, and whether it is timely.
///
/// The C++ overrides are process-wide. Here they are set on this value, which
/// the caller passes in. This is `StrongKeyRequirements`' equivalent of the free
/// functions `RequiresStrongKey` and `CheckStrongKeyRequirement`.
pub struct StrongKeyRequirements<'a> {
    keys: &'a dyn CertificateKeyParser,
    build: &'a dyn PreloadedStrongKeysBuild,
    source_override: Option<&'a dyn PreloadedStrongKeysSource>,
    always_timely_for_testing: bool,
}

impl<'a> StrongKeyRequirements<'a> {
    /// Uses the compiled-in list, which is timely only if it is recent.
    pub fn new(
        keys: &'a dyn CertificateKeyParser,
        build: &'a dyn PreloadedStrongKeysBuild,
    ) -> Self {
        Self {
            keys,
            build,
            source_override: None,
            always_timely_for_testing: false,
        }
    }

    /// `SetPreloadedStrongKeysSourceForTesting`: uses `source` instead of the
    /// compiled-in list, and, if `always_timely_for_testing` is true, treats the
    /// list as timely whatever its age.
    pub fn with_source_for_testing(
        mut self,
        source: Option<&'a dyn PreloadedStrongKeysSource>,
        always_timely_for_testing: bool,
    ) -> Self {
        self.source_override = source;
        self.always_timely_for_testing = always_timely_for_testing;
        self
    }

    /// `HasStrongPublicKey` of the anonymous namespace: the certificate's key
    /// is strong.
    fn has_strong_public_key(&self, cert_buffer: &dyn CryptoBuffer) -> bool {
        let Some(spki) = self.keys.extract_spki_from_der_cert(cert_buffer.bytes()) else {
            return false;
        };
        match self.keys.parse_public_key(spki) {
            None => false,
            Some(public_key) => is_strong_public_key(&public_key),
        }
    }

    /// `HasOnlyStrongPublicKeys`: every certificate of `chain` has a strong key.
    pub fn has_only_strong_public_keys(&self, chain: &dyn X509Certificate) -> bool {
        chain
            .cert_buffers()
            .iter()
            .all(|cert_buffer| self.has_strong_public_key(cert_buffer.as_ref()))
    }

    /// `IsBuildTimely`: the list was built less than 70 days (10 weeks) before
    /// `current_time`, or it is always timely for testing.
    fn is_build_timely(&self, current_time: Time) -> bool {
        if self.always_timely_for_testing {
            return true;
        }
        let build_time = self.build.build_time();
        // Match HSTS, CT, and static key pinning timeliness (10 weeks).
        (current_time - build_time).in_days() < 70
    }

    /// `RequiresStrongKey`: true if `host`, or a parent domain of it that
    /// includes subdomains, is in the list, and the list is timely.
    pub fn requires_strong_key(&self, host: &str, current_time: Time) -> bool {
        if !self.is_build_timely(current_time) {
            return false;
        }
        let source = match self.source_override {
            Some(source) => source,
            None => match self.build.compiled_source() {
                Some(source) => source,
                None => return false,
            },
        };

        let normalized_host = normalize_host(host);
        if normalized_host.is_empty() {
            return false;
        }

        let mut search_hostname: &str = &normalized_host;
        loop {
            let entry = source.find_host(search_hostname);
            if let Some(entry) = entry {
                if entry.include_subdomains || search_hostname == normalized_host {
                    return true;
                }
            }
            let Some(dot_pos) = search_hostname.find('.') else {
                return false;
            };
            // The dot is one byte, so the next byte index is a char boundary.
            let Some(rest) = search_hostname.get(dot_pos + 1..) else {
                return false;
            };
            search_hostname = rest;
        }
    }

    /// `CheckStrongKeyRequirement`: true if `host` does not need strong keys, or
    /// if `cert_chain` is present and all its keys are strong.
    pub fn check_strong_key_requirement(
        &self,
        host: &str,
        cert_chain: Option<&dyn X509Certificate>,
        current_time: Time,
    ) -> bool {
        if !self.requires_strong_key(host, current_time) {
            return true;
        }
        cert_chain.is_some_and(|chain| self.has_only_strong_public_keys(chain))
    }
}
