// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/components/certificate_provider/thread_safe_certificate_map.h`
//! and `.cc`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard};

use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use net_cert_s2::asn1_util::extract_spki_from_der_cert;
use net_ssl_s1::x509_certificate::X509Certificate;

use crate::certificate_info::{CertificateInfo, CertificateInfoList};

/// A SHA-256 fingerprint of a DER certificate, `net::SHA256HashValue`. The
/// arrays compare byte by byte, as the C++ `operator<` does.
type Fingerprint = [u8; 32];

/// The certificate that one extension provides, and the order in which the
/// extension started to provide it.
#[derive(Clone, Debug)]
struct SequencedCertificateEntry {
    info: CertificateInfo,
    /// Used to break ties when multiple extensions provide the same
    /// certificate; the extension that started providing it first wins.
    sequence: u64,
}

/// `base::flat_map<std::string, SequencedCertificateEntry>`, ordered by
/// extension id.
type ExtensionToCertificateMap = BTreeMap<String, SequencedCertificateEntry>;

#[derive(Default)]
struct State {
    next_sequence: u64,
    /// The keys are the fingerprints of the certificates.
    fingerprint_to_extension_and_cert: BTreeMap<Fingerprint, ExtensionToCertificateMap>,
    /// The keys are DER-encoded X.509 Subject Public Key Infos.
    spki_to_extension_and_cert: BTreeMap<Vec<u8>, ExtensionToCertificateMap>,
}

/// Maps certificates to the extensions that provide them. Every method may be
/// called from any thread.
///
/// `primitives` computes the SHA-256 fingerprints of the certificates.
pub struct ThreadSafeCertificateMap {
    primitives: Box<dyn Primitives + Send + Sync>,
    state: Mutex<State>,
}

impl ThreadSafeCertificateMap {
    pub fn new(primitives: Box<dyn Primitives + Send + Sync>) -> Self {
        ThreadSafeCertificateMap {
            primitives,
            state: Mutex::new(State::default()),
        }
    }

    /// The lock never guards a state that a panic can leave half-changed with
    /// an invariant broken, so a poisoned lock is used as it is.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// `net::X509Certificate::CalculateFingerprint256` of the DER bytes.
    fn fingerprint(&self, cert: &dyn X509Certificate) -> Fingerprint {
        sha256(self.primitives.as_ref(), cert.cert_buffer().bytes())
    }

    /// Updates the certificates provided by extension `extension_id` to be
    /// `certificates`.
    ///
    /// An entry without a certificate is skipped.
    pub fn update_certificates_for_extension(
        &self,
        extension_id: &str,
        certificates: &CertificateInfoList,
    ) {
        let mut guard = self.lock();
        let State {
            next_sequence,
            fingerprint_to_extension_and_cert,
            spki_to_extension_and_cert,
        } = &mut *guard;

        let mut current_fingerprints = BTreeSet::new();
        let mut current_spkis: BTreeSet<Vec<u8>> = BTreeSet::new();
        for cert_info in certificates {
            let Some(certificate) = cert_info.certificate.as_deref() else {
                continue;
            };
            let fingerprint = self.fingerprint(certificate);
            current_fingerprints.insert(fingerprint);
            let map = fingerprint_to_extension_and_cert
                .entry(fingerprint)
                .or_default();
            let entry = map
                .entry(extension_id.to_string())
                .or_insert_with(|| new_entry(next_sequence));
            entry.info = cert_info.clone();

            let spki = get_subject_public_key_info(certificate);
            current_spkis.insert(spki.clone());
            let map = spki_to_extension_and_cert.entry(spki).or_default();
            let entry = map
                .entry(extension_id.to_string())
                .or_insert_with(|| new_entry(next_sequence));
            entry.info = cert_info.clone();
        }

        // Remove entries for certificates that the extension no longer provides.
        for (fingerprint, map) in fingerprint_to_extension_and_cert.iter_mut() {
            if !current_fingerprints.contains(fingerprint) {
                map.remove(extension_id);
            }
        }
        fingerprint_to_extension_and_cert.retain(|_, map| !map.is_empty());

        for (spki, map) in spki_to_extension_and_cert.iter_mut() {
            if !current_spkis.contains(spki) {
                map.remove(extension_id);
            }
        }
        spki_to_extension_and_cert.retain(|_, map| !map.is_empty());
    }

    /// Returns all currently provided certificates, in the order of their
    /// fingerprints.
    pub fn get_certificates(&self) -> Vec<Arc<dyn X509Certificate>> {
        let state = self.lock();
        let mut certificates = Vec::new();
        for extension_to_certificate_map in state.fingerprint_to_extension_and_cert.values() {
            // If there are multiple entries with the same fingerprint, they are
            // the same certificate as SHA256 should not have collisions. Since
            // we need each certificate only once, any entry can be returned.
            if let Some((_, entry)) = extension_to_certificate_map.iter().next() {
                if let Some(certificate) = &entry.info.certificate {
                    certificates.push(Arc::clone(certificate));
                }
            }
        }
        certificates
    }

    /// Looks up `cert`. Returns true if the certificate was added by any
    /// previous update.
    ///
    /// If the certificate was provided in the most recent update,
    /// `is_currently_provided` is set to true, `extension_id` to that
    /// extension's id and `info` to the stored info. Otherwise
    /// `is_currently_provided` is set to false and `info` and `extension_id`
    /// are not changed. If several extensions provide the certificate, the one
    /// that started providing it first is returned.
    pub fn look_up_certificate(
        &self,
        cert: &dyn X509Certificate,
        is_currently_provided: &mut bool,
        info: &mut CertificateInfo,
        extension_id: &mut String,
    ) -> bool {
        *is_currently_provided = false;
        let fingerprint = self.fingerprint(cert);

        let state = self.lock();
        let Some(map) = state.fingerprint_to_extension_and_cert.get(&fingerprint) else {
            return false;
        };
        Self::copy_first_provider(map, is_currently_provided, info, extension_id);
        true
    }

    /// Looks up the certificate whose DER-encoded Subject Public Key Info is
    /// `subject_public_key_info`. The results are as for
    /// [`Self::look_up_certificate`].
    pub fn look_up_certificate_by_spki(
        &self,
        subject_public_key_info: &[u8],
        is_currently_provided: &mut bool,
        info: &mut CertificateInfo,
        extension_id: &mut String,
    ) -> bool {
        *is_currently_provided = false;

        let state = self.lock();
        let Some(map) = state
            .spki_to_extension_and_cert
            .get(subject_public_key_info)
        else {
            return false;
        };
        Self::copy_first_provider(map, is_currently_provided, info, extension_id);
        true
    }

    /// Copies the entry of the extension that started providing the
    /// certificate first, if any extension provides it.
    fn copy_first_provider(
        map: &ExtensionToCertificateMap,
        is_currently_provided: &mut bool,
        info: &mut CertificateInfo,
        extension_id: &mut String,
    ) {
        if let Some((id, entry)) = map.iter().min_by_key(|(_, entry)| entry.sequence) {
            *is_currently_provided = true;
            *info = entry.info.clone();
            *extension_id = id.clone();
        }
    }

    /// Removes every association of stored certificates to the extension. The
    /// certificates themselves are remembered.
    pub fn remove_extension(&self, extension_id: &str) {
        let mut state = self.lock();
        Self::remove_certificates_provided_by_extension(&mut state, extension_id);
    }

    fn remove_certificates_provided_by_extension(state: &mut State, extension_id: &str) {
        for map in state.fingerprint_to_extension_and_cert.values_mut() {
            map.remove(extension_id);
        }
        for map in state.spki_to_extension_and_cert.values_mut() {
            map.remove(extension_id);
        }
    }
}

/// Creates the entry of an extension that starts to provide a certificate. It
/// takes the next sequence number.
fn new_entry(next_sequence: &mut u64) -> SequencedCertificateEntry {
    let sequence = *next_sequence;
    *next_sequence += 1;
    SequencedCertificateEntry {
        info: CertificateInfo::default(),
        sequence,
    }
}

/// Returns the DER-encoded Subject Public Key Info of `certificate`, or an
/// empty value if it cannot be extracted.
fn get_subject_public_key_info(certificate: &dyn X509Certificate) -> Vec<u8> {
    extract_spki_from_der_cert(certificate.cert_buffer().bytes())
        .map(<[u8]>::to_vec)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
