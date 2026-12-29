// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/client_cert_matcher.h` and `net/ssl/client_cert_matcher.cc`:
//! matches client certificates against the issuers that a server requests, and
//! finds the intermediates from a set of sources.

use std::collections::BTreeMap;
use std::sync::Arc;

use chromium_base::time::Clock;
use net_cert_s2::asn1_util::{
    extract_issuer_and_subject_from_der_cert, extract_subject_from_der_cert,
};
use net_cert_s3::client_cert_identity::{
    ClientCertIdentity, ClientCertIdentityList, ClientCertIdentitySorter,
};
use net_cert_s3::x509_util::crypto_buffer_as_span;
use net_ssl_s1::ssl_cert_request_info::SSLCertRequestInfo;
use net_ssl_s1::x509_certificate::{CryptoBuffer, X509Certificate};

/// `ClientCertIssuerSource`: a source of certificates, which are searched by
/// their subject TLV.
///
/// The C++ method is not `const`. Here it takes `&self`, so that a collection of
/// sources can be searched while it is borrowed, as the C++ `const&` argument
/// allows. A source that changes its state needs interior mutability.
pub trait ClientCertIssuerSource {
    /// Returns the certificates of this source whose subject TLV is `name`.
    fn get_certs_by_name(&self, name: &[u8]) -> Vec<Arc<dyn CryptoBuffer>>;
}

/// `ClientCertIssuerSourceCollection`.
pub type ClientCertIssuerSourceCollection = Vec<Box<dyn ClientCertIssuerSource>>;

/// `ClientCertIssuerSourceGetterCallback`: receives the collection of sources.
pub type ClientCertIssuerSourceGetterCallback = Box<dyn FnOnce(ClientCertIssuerSourceCollection)>;

/// `ClientCertIssuerSourceGetter`: gives the collection of sources to the
/// callback, which may run later.
pub type ClientCertIssuerSourceGetter = Box<dyn FnOnce(ClientCertIssuerSourceGetterCallback)>;

/// `ClientCertIssuerSourceInMemory`: searches a static set of certificates.
pub struct ClientCertIssuerSourceInMemory {
    /// Holds a reference to every certificate. The map refers to the same
    /// buffers, so it is kept with them.
    certs: Vec<Arc<dyn CryptoBuffer>>,
    /// The subject TLV of each certificate, to the certificates with that
    /// subject, in the order they were given.
    cert_map: BTreeMap<Vec<u8>, Vec<Arc<dyn CryptoBuffer>>>,
}

impl ClientCertIssuerSourceInMemory {
    /// `ClientCertIssuerSourceInMemory(certs)`. A certificate whose subject
    /// cannot be extracted is not in the map.
    pub fn new(certs: Vec<Arc<dyn CryptoBuffer>>) -> Self {
        let mut cert_map: BTreeMap<Vec<u8>, Vec<Arc<dyn CryptoBuffer>>> = BTreeMap::new();
        for cert in &certs {
            if let Some(subject) =
                extract_subject_from_der_cert(crypto_buffer_as_span(cert.as_ref()))
            {
                cert_map
                    .entry(subject.to_vec())
                    .or_default()
                    .push(Arc::clone(cert));
            }
        }
        Self { certs, cert_map }
    }
}

impl ClientCertIssuerSourceInMemory {
    /// The certificates that the source holds.
    pub fn certs(&self) -> &[Arc<dyn CryptoBuffer>] {
        &self.certs
    }
}

impl ClientCertIssuerSource for ClientCertIssuerSourceInMemory {
    fn get_certs_by_name(&self, name: &[u8]) -> Vec<Arc<dyn CryptoBuffer>> {
        self.cert_map.get(name).cloned().unwrap_or_default()
    }
}

/// `FindIssuerCert`. Searches `sources` for a certificate whose subject is
/// `current_issuer`. If one is found, it is added to `intermediates`,
/// `current_issuer` and `current_subject` are set from it, and true is returned.
fn find_issuer_cert(
    sources: &ClientCertIssuerSourceCollection,
    intermediates: &mut Vec<Arc<dyn CryptoBuffer>>,
    current_issuer: &mut Vec<u8>,
    current_subject: &mut Vec<u8>,
) -> bool {
    for source in sources {
        let issuers = source.get_certs_by_name(current_issuer);
        for issuer in issuers {
            let extracted =
                extract_issuer_and_subject_from_der_cert(crypto_buffer_as_span(issuer.as_ref()))
                    .map(|(issuer_tlv, subject_tlv)| (issuer_tlv.to_vec(), subject_tlv.to_vec()));
            if let Some((next_issuer, next_subject)) = extracted {
                // The first matching issuer found at each step is used. This
                // algorithm doesn't do a full graph exploration.
                *current_issuer = next_issuer;
                *current_subject = next_subject;
                intermediates.push(issuer);
                return true;
            }
        }
    }
    false
}

/// `MatchClientCertificateIssuers`. Returns true when the chain of `cert` leads
/// to one of `cert_authorities`, and sets `intermediates` to the chain found.
fn match_client_certificate_issuers(
    cert: &dyn X509Certificate,
    cert_authorities: &[Vec<u8>],
    sources: &ClientCertIssuerSourceCollection,
    intermediates: &mut Vec<Arc<dyn CryptoBuffer>>,
) -> bool {
    const MAX_DEPTH: usize = 20;
    intermediates.clear();

    // If the request didn't supply `cert_authorities`, all client certs are
    // returned.
    if cert_authorities.is_empty() {
        return true;
    }

    let Some((issuer, subject)) = extract_issuer_and_subject_from_der_cert(crypto_buffer_as_span(
        cert.cert_buffer().as_ref(),
    )) else {
        return false;
    };
    let mut current_issuer: Vec<u8> = issuer.to_vec();
    let mut current_subject: Vec<u8> = subject.to_vec();

    while intermediates.len() < MAX_DEPTH {
        // If the current cert in the chain is issued by one of the names in
        // `cert_authorities`, this chain matches the request.
        if cert_authorities
            .iter()
            .any(|authority| authority.as_slice() == current_issuer.as_slice())
        {
            return true;
        }

        // If the chain reached a self-issued cert before matching the requested
        // `cert_authorities`, give up.
        if current_issuer == current_subject {
            return false;
        }

        // Look for an issuer of the current cert.
        if !find_issuer_cert(
            sources,
            intermediates,
            &mut current_issuer,
            &mut current_subject,
        ) {
            // No issuers were found, give up.
            return false;
        }
    }
    false
}

/// An identity that is kept, with its intermediates.
pub type KeptIdentity = (Box<dyn ClientCertIdentity>, Vec<Arc<dyn CryptoBuffer>>);

/// `FilterMatchingClientCertIdentities`.
///
/// Keeps the identities whose certificate is valid at the time of `clock`, and
/// whose chain matches the request, using `sources` for the intermediates. Each
/// kept identity comes with its intermediates, in the order of the chain. The
/// C++ stores them into the identity with `SetIntermediates`. The identity trait
/// gives no mutable access to its data, so the caller applies them.
///
/// The result is sorted with [`ClientCertIdentitySorter`]. The C++ sort is not
/// stable. The sort here is, so equal identities keep their order.
pub fn filter_matching_client_cert_identities(
    identities: ClientCertIdentityList,
    request: &SSLCertRequestInfo,
    sources: &ClientCertIssuerSourceCollection,
    clock: &dyn Clock,
) -> Vec<KeptIdentity> {
    let now = clock.now();
    let mut kept: Vec<KeptIdentity> = Vec::new();
    for identity in identities {
        let cert = identity.certificate();

        // Only offer unexpired certificates.
        if now < cert.valid_start() {
            continue;
        }
        if now > cert.valid_expiry() {
            continue;
        }

        let mut intermediates = Vec::new();
        if !match_client_certificate_issuers(
            cert.as_ref(),
            &request.cert_authorities,
            sources,
            &mut intermediates,
        ) {
            continue;
        }
        kept.push((identity, intermediates));
    }

    let sorter = ClientCertIdentitySorter::new(clock);
    kept.sort_by(|(a, _), (b, _)| {
        if sorter.less(a.as_ref(), b.as_ref()) {
            std::cmp::Ordering::Less
        } else if sorter.less(b.as_ref(), a.as_ref()) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    kept
}
