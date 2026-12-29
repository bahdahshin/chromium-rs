// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/ssl_info_mojom_traits.{h,cc}`: the
//! `EnumTraits` of `net::SSLInfo::HandshakeType` and the `StructTraits` of
//! `net::SSLInfo`.
//!
//! The C++ getters of `StructTraits<SSLInfoDataView, SSLInfo>` are the functions
//! [`cert`] to [`is_fatal_cert_error`] below, and [`write`] builds the mojom
//! struct from them. The signed certificate timestamps are written through
//! [`SignedCertificateTimestampToMojom`], which the caller supplies, because
//! the SCT fields are not reachable through the marker trait of `net_ssl_s1`.

use std::sync::Arc;

use chromium_mojom::services::network::public::mojom::hash_value::SHA256HashValue as WireHash;
use chromium_mojom::services::network::public::mojom::ssl_info::{
    SSLInfo as Wire, SSLInfoHandshakeType as WireHandshakeType,
};
use net_base_s2::hash_value::SHA256HashValue;
use net_ssl_s1::ct_policy_status::CtPolicyCompliance;
use net_ssl_s1::signed_certificate_timestamp_and_status::SignedCertificateTimestampAndStatusList;
use net_ssl_s1::ssl_info::{HandshakeType, SSLInfo};
use net_ssl_s1::x509_certificate::X509Certificate;
use services_network_s12::ct_policy_status_mojom_traits::CtPolicyComplianceTraits;
use services_network_s15::x509_certificate_mojom_traits::{
    x509_certificate_from_mojom, x509_certificate_to_mojom, X509CertificateFactory,
};

use crate::signed_certificate_timestamp_and_status_mojom_traits as sct_and_status_traits;
use crate::signed_certificate_timestamp_and_status_mojom_traits::SignedCertificateTimestampToMojom;

/// `EnumTraits<SSLInfoHandshakeType, net::SSLInfo::HandshakeType>::FromMojom`.
pub fn handshake_type_from_mojom(input: WireHandshakeType) -> HandshakeType {
    match input {
        WireHandshakeType::kUnknown => HandshakeType::Unknown,
        WireHandshakeType::kResume => HandshakeType::Resume,
        WireHandshakeType::kFull => HandshakeType::Full,
    }
}

/// `EnumTraits<SSLInfoHandshakeType, net::SSLInfo::HandshakeType>::ToMojom`.
pub fn handshake_type_to_mojom(type_: HandshakeType) -> WireHandshakeType {
    match type_ {
        HandshakeType::Unknown => WireHandshakeType::kUnknown,
        HandshakeType::Resume => WireHandshakeType::kResume,
        HandshakeType::Full => WireHandshakeType::kFull,
    }
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::cert`.
pub fn cert(info: &SSLInfo) -> Option<&Arc<dyn X509Certificate>> {
    info.cert.as_ref()
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::unverified_cert`.
pub fn unverified_cert(info: &SSLInfo) -> Option<&Arc<dyn X509Certificate>> {
    info.unverified_cert.as_ref()
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::cert_status`.
pub fn cert_status(info: &SSLInfo) -> u32 {
    info.cert_status
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::key_exchange_group`.
pub fn key_exchange_group(info: &SSLInfo) -> u16 {
    info.key_exchange_group
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::peer_signature_algorithm`.
pub fn peer_signature_algorithm(info: &SSLInfo) -> u16 {
    info.peer_signature_algorithm
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::connection_status`.
pub fn connection_status(info: &SSLInfo) -> i32 {
    info.connection_status
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::is_issued_by_known_root`.
pub fn is_issued_by_known_root(info: &SSLInfo) -> bool {
    info.is_issued_by_known_root
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::pkp_bypassed`.
pub fn pkp_bypassed(info: &SSLInfo) -> bool {
    info.pkp_bypassed
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::client_cert_sent`.
pub fn client_cert_sent(info: &SSLInfo) -> bool {
    info.client_cert_sent
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::encrypted_client_hello`.
pub fn encrypted_client_hello(info: &SSLInfo) -> bool {
    info.encrypted_client_hello
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::handshake_type`.
pub fn handshake_type(info: &SSLInfo) -> HandshakeType {
    info.handshake_type
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::public_key_hashes`.
pub fn public_key_hashes(info: &SSLInfo) -> &[SHA256HashValue] {
    &info.public_key_hashes
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::signed_certificate_timestamps`.
pub fn signed_certificate_timestamps(info: &SSLInfo) -> &SignedCertificateTimestampAndStatusList {
    &info.signed_certificate_timestamps
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::ct_policy_compliance`.
pub fn ct_policy_compliance(info: &SSLInfo) -> CtPolicyCompliance {
    info.ct_policy_compliance
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::is_fatal_cert_error`.
pub fn is_fatal_cert_error(info: &SSLInfo) -> bool {
    info.is_fatal_cert_error
}

/// The serialization of a `SSLInfo` into the mojom struct, from the getters
/// above. A certificate that is null is written as null. `None` where a
/// signed certificate timestamp has no mojom form (see
/// [`sct_and_status_traits::write`]), so the whole `SSLInfo` is refused.
pub fn write(info: &SSLInfo, sct_writer: &dyn SignedCertificateTimestampToMojom) -> Option<Wire> {
    let signed_certificate_timestamps = signed_certificate_timestamps(info)
        .iter()
        .map(|sct| sct_and_status_traits::write(sct, sct_writer))
        .collect::<Option<Vec<_>>>()?;
    Some(Wire {
        cert: cert(info).map(|cert| x509_certificate_to_mojom(cert.as_ref())),
        unverified_cert: unverified_cert(info).map(|cert| x509_certificate_to_mojom(cert.as_ref())),
        cert_status: cert_status(info),
        key_exchange_group: key_exchange_group(info),
        peer_signature_algorithm: peer_signature_algorithm(info),
        connection_status: connection_status(info),
        is_issued_by_known_root: is_issued_by_known_root(info),
        pkp_bypassed: pkp_bypassed(info),
        client_cert_sent: client_cert_sent(info),
        encrypted_client_hello: encrypted_client_hello(info),
        handshake_type: handshake_type_to_mojom(handshake_type(info)),
        public_key_hashes: public_key_hashes(info)
            .iter()
            .map(|hash| WireHash { data: *hash })
            .collect(),
        signed_certificate_timestamps,
        ct_policy_compliance: CtPolicyComplianceTraits::to_mojom(ct_policy_compliance(info)),
        is_fatal_cert_error: is_fatal_cert_error(info),
    })
}

/// `StructTraits<SSLInfoDataView, SSLInfo>::Read`. The scalar fields are set
/// first, as in the C++, then the certificates, the public key hashes, the SCTs,
/// the handshake type and the CT policy compliance are read in that order. A
/// refused certificate or SCT refuses the whole `SSLInfo`.
///
/// `early_data_received` and `early_data_accepted` are not sent over the pipe,
/// so they stay `false`. `crs_root_id` and the server padding flags are not set
/// by the C++ traits either.
pub fn read(data: Wire, factory: &dyn X509CertificateFactory) -> Option<SSLInfo> {
    let cert = match data.cert {
        Some(cert) => Some(x509_certificate_from_mojom(&cert, factory)?),
        None => None,
    };
    let unverified_cert = match data.unverified_cert {
        Some(cert) => Some(x509_certificate_from_mojom(&cert, factory)?),
        None => None,
    };
    let public_key_hashes = data
        .public_key_hashes
        .into_iter()
        .map(|hash| hash.data)
        .collect();
    let signed_certificate_timestamps = data
        .signed_certificate_timestamps
        .into_iter()
        .map(sct_and_status_traits::read)
        .collect::<Option<Vec<_>>>()?;
    Some(SSLInfo {
        cert,
        unverified_cert,
        cert_status: data.cert_status,
        key_exchange_group: data.key_exchange_group,
        peer_signature_algorithm: data.peer_signature_algorithm,
        connection_status: data.connection_status,
        is_issued_by_known_root: data.is_issued_by_known_root,
        pkp_bypassed: data.pkp_bypassed,
        client_cert_sent: data.client_cert_sent,
        encrypted_client_hello: data.encrypted_client_hello,
        handshake_type: handshake_type_from_mojom(data.handshake_type),
        public_key_hashes,
        signed_certificate_timestamps,
        ct_policy_compliance: CtPolicyComplianceTraits::from_mojom(data.ct_policy_compliance),
        is_fatal_cert_error: data.is_fatal_cert_error,
        ..SSLInfo::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::ct_policy_status::CTPolicyCompliance as WireCt;
    use chromium_mojom::services::network::public::mojom::hash_value::SHA256HashValue as WireHash;
    use chromium_mojom::services::network::public::mojom::sct_status_flags::SCTVerifyStatus as WireStatus;
    use chromium_mojom::services::network::public::mojom::signed_certificate_timestamp::{
        DigitallySigned as WireDigitallySigned, SCTOrigin as WireOrigin, SCTVersion as WireVersion,
        SignedCertificateTimestamp as WireSct,
    };
    use chromium_mojom::services::network::public::mojom::signed_certificate_timestamp_and_status::SignedCertificateTimestampAndStatus as WireSctAndStatus;
    use chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate as WireCert;
    use net_ssl_s1::signed_certificate_timestamp_and_status::{
        SignedCertificateTimestamp, SignedCertificateTimestampAndStatus,
    };
    use net_ssl_s1::x509_certificate::{
        CertPrincipal, CryptoBuffer, SignatureAlgorithm, UnsafeCreateOptions,
    };
    use std::cell::RefCell;

    /// A stand-in for the certificate parser: the DER bytes are kept as given,
    /// and no certificate is checked. The chain is the certificate and its
    /// intermediates.
    #[derive(Debug)]
    struct FakeBuffer(Vec<u8>);

    impl CryptoBuffer for FakeBuffer {
        fn bytes(&self) -> &[u8] {
            &self.0
        }
    }

    #[derive(Debug)]
    struct FakeCert {
        cert_buffers: Vec<Arc<dyn CryptoBuffer>>,
        subject: CertPrincipal,
        issuer: CertPrincipal,
    }

    impl X509Certificate for FakeCert {
        fn serial_number(&self) -> &[u8] {
            &[]
        }
        fn subject(&self) -> &CertPrincipal {
            &self.subject
        }
        fn issuer(&self) -> &CertPrincipal {
            &self.issuer
        }
        fn valid_start(&self) -> chromium_base::time::Time {
            chromium_base::time::Time::UNIX_EPOCH
        }
        fn valid_expiry(&self) -> chromium_base::time::Time {
            chromium_base::time::Time::UNIX_EPOCH
        }
        fn signature_algorithm(&self) -> Option<SignatureAlgorithm> {
            None
        }
        fn set_valid_start_for_testing(&mut self, _time: chromium_base::time::Time) {}
        fn set_valid_expiry_for_testing(&mut self, _time: chromium_base::time::Time) {}
        fn cert_buffer(&self) -> &Arc<dyn CryptoBuffer> {
            &self.cert_buffers[0]
        }
        fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
            &self.cert_buffers
        }
        fn equals_excluding_chain(&self, other: &dyn X509Certificate) -> bool {
            self.cert_buffer().bytes() == other.cert_buffer().bytes()
        }
        fn equals_including_chain(&self, other: &dyn X509Certificate) -> bool {
            self.cert_buffers().len() == other.cert_buffers().len()
                && self
                    .cert_buffers()
                    .iter()
                    .zip(other.cert_buffers())
                    .all(|(a, b)| a.bytes() == b.bytes())
        }
        fn has_expired(&self) -> bool {
            false
        }
        fn verify_name_match(&self, _hostname: &str) -> bool {
            false
        }
    }

    /// Creates a [`FakeCert`] from the chain. The factory records the options it
    /// was called with, and refuses an empty chain.
    #[derive(Default)]
    struct FakeFactory {
        options_seen: RefCell<Vec<UnsafeCreateOptions>>,
    }

    impl X509CertificateFactory for FakeFactory {
        fn create_from_der_cert_chain_unsafe(
            &self,
            cert_chain: &[&[u8]],
            options: UnsafeCreateOptions,
        ) -> Option<Arc<dyn X509Certificate>> {
            self.options_seen.borrow_mut().push(options);
            let (first, rest) = cert_chain.split_first()?;
            let mut cert_buffers: Vec<Arc<dyn CryptoBuffer>> =
                vec![Arc::new(FakeBuffer(first.to_vec()))];
            cert_buffers.extend(
                rest.iter()
                    .map(|der| Arc::new(FakeBuffer(der.to_vec())) as Arc<dyn CryptoBuffer>),
            );
            Some(Arc::new(FakeCert {
                cert_buffers,
                subject: CertPrincipal::default(),
                issuer: CertPrincipal::default(),
            }))
        }
    }

    fn wire_cert(der: &[u8]) -> WireCert {
        WireCert {
            cert: der.to_vec(),
            intermediates: Vec::new(),
        }
    }

    #[test]
    fn handshake_type_round_trips_all_values() {
        for (wire, native) in [
            (WireHandshakeType::kUnknown, HandshakeType::Unknown),
            (WireHandshakeType::kResume, HandshakeType::Resume),
            (WireHandshakeType::kFull, HandshakeType::Full),
        ] {
            assert_eq!(handshake_type_from_mojom(wire), native);
            assert_eq!(handshake_type_to_mojom(native), wire);
        }
    }

    #[test]
    fn default_wire_struct_reads_as_default_ssl_info() {
        let factory = FakeFactory::default();
        let out = read(Wire::default(), &factory).expect("the default struct is valid");
        assert!(out.cert.is_none());
        assert!(out.unverified_cert.is_none());
        assert_eq!(out.cert_status, 0);
        assert_eq!(out.connection_status, 0);
        assert_eq!(out.handshake_type, HandshakeType::Unknown);
        assert!(out.public_key_hashes.is_empty());
        assert!(out.signed_certificate_timestamps.is_empty());
        assert_eq!(
            out.ct_policy_compliance,
            CtPolicyCompliance::CompliesViaScts
        );
        assert!(!out.early_data_received);
        assert!(!out.early_data_accepted);
        assert!(factory.options_seen.borrow().is_empty());
    }

    #[test]
    fn non_default_fields_are_read() {
        let factory = FakeFactory::default();
        let mut hash = [0u8; 32];
        hash[0] = 0x01;
        hash[1] = 0x02;
        let wire = Wire {
            cert: Some(wire_cert(b"ok_cert")),
            unverified_cert: Some(wire_cert(b"intermediate")),
            cert_status: 0x0000_0002,
            key_exchange_group: 1024,
            peer_signature_algorithm: 0x0804,
            connection_status: 0x0030_0039,
            is_issued_by_known_root: true,
            pkp_bypassed: true,
            client_cert_sent: true,
            encrypted_client_hello: true,
            handshake_type: WireHandshakeType::kFull,
            public_key_hashes: vec![WireHash { data: hash }],
            signed_certificate_timestamps: vec![WireSctAndStatus {
                sct: WireSct {
                    version: WireVersion::kV1,
                    log_id: "unknown_log_id".to_owned(),
                    timestamp: chromium_base::time::Time::UNIX_EPOCH,
                    extensions: b"extensions".to_vec(),
                    signature: WireDigitallySigned {
                        signature_scheme: 0x0401,
                        signature: b"signature".to_vec(),
                    },
                    origin: WireOrigin::kEmbedded,
                    log_description: String::new(),
                },
                status: WireStatus::kLogUnknown,
            }],
            ct_policy_compliance: WireCt::kCtPolicyNotEnoughScts,
            is_fatal_cert_error: true,
        };
        let out = read(wire, &factory).expect("every part is valid");

        assert_eq!(cert_status(&out), 0x0000_0002);
        assert_eq!(key_exchange_group(&out), 1024);
        assert_eq!(peer_signature_algorithm(&out), 0x0804);
        assert_eq!(connection_status(&out), 0x0030_0039);
        assert!(is_issued_by_known_root(&out));
        assert!(pkp_bypassed(&out));
        assert!(client_cert_sent(&out));
        assert!(encrypted_client_hello(&out));
        assert_eq!(handshake_type(&out), HandshakeType::Full);
        assert_eq!(public_key_hashes(&out), [hash]);
        assert_eq!(
            ct_policy_compliance(&out),
            CtPolicyCompliance::NotEnoughScts
        );
        assert!(is_fatal_cert_error(&out));
        assert!(!out.early_data_received);
        assert!(!out.early_data_accepted);

        let leaf = cert(&out).expect("the certificate is set");
        assert_eq!(leaf.cert_buffer().bytes(), b"ok_cert");
        let unverified_leaf = unverified_cert(&out).expect("the unverified certificate is set");
        assert_eq!(unverified_leaf.cert_buffer().bytes(), b"intermediate");

        let scts = signed_certificate_timestamps(&out);
        assert_eq!(scts.len(), 1);
        assert_eq!(
            scts[0].status,
            net_ssl_s1::sct_status_flags::SctVerifyStatus::LogUnknown
        );
        assert!(scts[0].sct.is_some());

        // Both certificates are read with `printable_string_is_utf8` set.
        assert!(factory
            .options_seen
            .borrow()
            .iter()
            .all(|options| options.printable_string_is_utf8));
    }

    #[test]
    fn refused_certificate_refuses_the_whole_struct() {
        let refusing = RefusingFactory;
        assert!(read(Wire::default(), &refusing).is_some());
        let wire = Wire {
            cert: Some(wire_cert(b"x")),
            ..Wire::default()
        };
        assert!(read(wire, &refusing).is_none());
        let wire = Wire {
            unverified_cert: Some(wire_cert(b"y")),
            ..Wire::default()
        };
        assert!(read(wire, &refusing).is_none());
    }

    struct RefusingFactory;

    impl X509CertificateFactory for RefusingFactory {
        fn create_from_der_cert_chain_unsafe(
            &self,
            _cert_chain: &[&[u8]],
            _options: UnsafeCreateOptions,
        ) -> Option<Arc<dyn X509Certificate>> {
            None
        }
    }

    #[test]
    fn scts_with_an_empty_signature_refuse_the_struct() {
        let factory = FakeFactory::default();
        let wire = Wire {
            signed_certificate_timestamps: vec![WireSctAndStatus {
                sct: WireSct {
                    version: WireVersion::kV1,
                    log_id: "log".to_owned(),
                    timestamp: chromium_base::time::Time::UNIX_EPOCH,
                    extensions: Vec::new(),
                    signature: WireDigitallySigned {
                        signature_scheme: 0x0401,
                        signature: Vec::new(),
                    },
                    origin: WireOrigin::kEmbedded,
                    log_description: String::new(),
                },
                status: WireStatus::kOk,
            }],
            ..Wire::default()
        };
        assert!(read(wire, &factory).is_none());
    }

    /// The SCT of the tests. Its fields are not read here: the writer below
    /// knows each SCT by its address and gives the mojom SCT stored for it.
    #[derive(Debug)]
    struct FakeSct;

    impl SignedCertificateTimestamp for FakeSct {}

    #[derive(Default)]
    struct FakeSctWriter {
        known: Vec<(Arc<dyn SignedCertificateTimestamp>, WireSct)>,
    }

    impl SignedCertificateTimestampToMojom for FakeSctWriter {
        fn sct_to_mojom(&self, sct: &dyn SignedCertificateTimestamp) -> Option<WireSct> {
            self.known
                .iter()
                .find(|(known, _)| {
                    std::ptr::addr_eq(
                        Arc::as_ptr(known),
                        sct as *const dyn SignedCertificateTimestamp,
                    )
                })
                .map(|(_, wire)| wire.clone())
        }
    }

    fn wire_sct_for_tests() -> WireSct {
        WireSct {
            version: WireVersion::kV1,
            log_id: "unknown_log_id".to_owned(),
            timestamp: chromium_base::time::Time::UNIX_EPOCH,
            extensions: b"extensions".to_vec(),
            signature: WireDigitallySigned {
                signature_scheme: 0x0401,
                signature: b"signature".to_vec(),
            },
            origin: WireOrigin::kEmbedded,
            log_description: String::new(),
        }
    }

    /// `SSLInfoTest`-like `Default`: the default `SSLInfo` is written as the
    /// default mojom struct, and reads back as the default `SSLInfo`.
    #[test]
    fn write_default_ssl_info() {
        let writer = FakeSctWriter::default();
        let wire = write(&SSLInfo::default(), &writer).expect("the default is valid");
        // The default CT compliance of `SSLInfo` is "details not available",
        // which is not the first (default) value of the mojom enum.
        assert_eq!(
            wire,
            Wire {
                ct_policy_compliance: WireCt::kCtPolicyComplianceDetailsNotAvailable,
                ..Wire::default()
            }
        );

        let factory = FakeFactory::default();
        let out = read(wire, &factory).expect("the written default reads back");
        assert!(out.cert.is_none());
        assert!(out.unverified_cert.is_none());
        assert_eq!(out.handshake_type, HandshakeType::Unknown);
        assert!(out.public_key_hashes.is_empty());
        assert!(out.signed_certificate_timestamps.is_empty());
        assert_eq!(
            out.ct_policy_compliance,
            CtPolicyCompliance::ComplianceDetailsNotAvailable
        );
    }

    /// `NonDefault`: every field is set, the struct is written, read back, and
    /// every field of the result is compared with the input.
    #[test]
    fn write_non_default_ssl_info_round_trips() {
        let factory = FakeFactory::default();
        let options = UnsafeCreateOptions::default();
        let leaf = factory
            .create_from_der_cert_chain_unsafe(&[b"ok_cert"], options)
            .expect("the certificate is valid");
        let intermediate = factory
            .create_from_der_cert_chain_unsafe(&[b"ok_cert_by_intermediate"], options)
            .expect("the intermediate is valid");
        let mut hash = [0u8; 32];
        hash[0] = 0x01;
        hash[1] = 0x02;
        let sct: Arc<dyn SignedCertificateTimestamp> = Arc::new(FakeSct);
        let writer = FakeSctWriter {
            known: vec![(Arc::clone(&sct), wire_sct_for_tests())],
        };
        let input = SSLInfo {
            cert: Some(leaf),
            unverified_cert: Some(intermediate),
            cert_status: 0x0000_0002,
            key_exchange_group: 1024,
            peer_signature_algorithm: 0x0804,
            connection_status: 0x0030_0039,
            is_issued_by_known_root: true,
            pkp_bypassed: true,
            client_cert_sent: true,
            encrypted_client_hello: true,
            handshake_type: HandshakeType::Full,
            public_key_hashes: vec![hash],
            signed_certificate_timestamps: vec![SignedCertificateTimestampAndStatus::new(
                Some(sct),
                net_ssl_s1::sct_status_flags::SctVerifyStatus::LogUnknown,
            )],
            ct_policy_compliance: CtPolicyCompliance::NotEnoughScts,
            is_fatal_cert_error: true,
            ..SSLInfo::default()
        };

        let wire = write(&input, &writer).expect("every part can be written");
        assert_eq!(
            wire.cert.as_ref().map(|c| c.cert.as_slice()),
            Some(&b"ok_cert"[..])
        );
        assert_eq!(
            wire.unverified_cert.as_ref().map(|c| c.cert.as_slice()),
            Some(&b"ok_cert_by_intermediate"[..])
        );
        assert_eq!(wire.public_key_hashes, vec![WireHash { data: hash }]);
        assert_eq!(wire.signed_certificate_timestamps.len(), 1);
        assert_eq!(
            wire.signed_certificate_timestamps[0].status,
            WireStatus::kLogUnknown
        );

        let out = read(wire, &factory).expect("the written struct reads back");
        assert_eq!(out.cert_status, input.cert_status);
        assert_eq!(out.key_exchange_group, input.key_exchange_group);
        assert_eq!(out.peer_signature_algorithm, input.peer_signature_algorithm);
        assert_eq!(out.connection_status, input.connection_status);
        assert!(out.is_issued_by_known_root);
        assert!(out.pkp_bypassed);
        assert!(out.client_cert_sent);
        assert!(out.encrypted_client_hello);
        assert_eq!(out.handshake_type, HandshakeType::Full);
        assert_eq!(out.public_key_hashes, input.public_key_hashes);
        assert_eq!(out.ct_policy_compliance, CtPolicyCompliance::NotEnoughScts);
        assert!(out.is_fatal_cert_error);
        assert!(!out.early_data_received);
        assert!(!out.early_data_accepted);
        assert_eq!(
            cert(&out).map(|c| c.cert_buffer().bytes().to_vec()),
            Some(b"ok_cert".to_vec())
        );
        assert_eq!(
            unverified_cert(&out).map(|c| c.cert_buffer().bytes().to_vec()),
            Some(b"ok_cert_by_intermediate".to_vec())
        );
        let scts = signed_certificate_timestamps(&out);
        assert_eq!(scts.len(), 1);
        assert_eq!(
            scts[0].status,
            net_ssl_s1::sct_status_flags::SctVerifyStatus::LogUnknown
        );
        assert!(scts[0].sct.is_some());
    }

    /// A signed certificate timestamp that the caller cannot write refuses the
    /// whole `SSLInfo`, as does a null timestamp, which has no mojom form.
    #[test]
    fn write_refuses_unwritable_signed_certificate_timestamps() {
        let sct: Arc<dyn SignedCertificateTimestamp> = Arc::new(FakeSct);
        let unknown_to_writer = SSLInfo {
            signed_certificate_timestamps: vec![SignedCertificateTimestampAndStatus::new(
                Some(sct),
                net_ssl_s1::sct_status_flags::SctVerifyStatus::Ok,
            )],
            ..SSLInfo::default()
        };
        assert!(write(&unknown_to_writer, &FakeSctWriter::default()).is_none());

        let null_sct = SSLInfo {
            signed_certificate_timestamps: vec![SignedCertificateTimestampAndStatus::new(
                None,
                net_ssl_s1::sct_status_flags::SctVerifyStatus::Ok,
            )],
            ..SSLInfo::default()
        };
        assert!(write(&null_sct, &FakeSctWriter::default()).is_none());
    }
}
