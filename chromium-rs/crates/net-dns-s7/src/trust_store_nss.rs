// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/internal/trust_store_nss.h` and
//! `net/cert/internal/trust_store_nss.cc`.
//!
//! The NSS library (PK11, CERT and SECMOD calls) is the [`Nss`] trait. The
//! caller supplies it, and every NSS call of the C++ is one method of it.
//! The trust setting of a certificate is `bssl::CertificateTrust` in the C++;
//! here it is the [`NssTrustValues`] trait. The parsed certificate
//! (`bssl::ParsedCertificate`) is the [`NssParsedCertificate`] trait, and its
//! parser is [`CertificateParser`].
//!
//! Differences from the C++:
//! - `EnsureNSSInit()` is not needed: the caller initializes NSS before it
//!   builds the [`Nss`] value.
//! - The NSS trust flags are given as three booleans, [`SslTrustFlags`]. The
//!   C++ tests the bits `CERTDB_TERMINAL_RECORD`, `CERTDB_TRUSTED` and
//!   `CERTDB_TRUSTED_CA` of `SEC_GET_TRUST_FLAGS(trust, trustSSL)` one by one,
//!   and each of these is one boolean.
//! - The C++ keeps the root certificate slots in a process-wide static that is
//!   built on first use. Here they are built on first use by each
//!   [`TrustStoreNSS`].
//! - The C++ logs an error and skips an issuer that fails to parse. Here the
//!   parser returns `None`, and the issuer is skipped in the same way.

use std::cell::OnceCell;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::Arc;

use net_cert_s4::platform_trust_store::{CertWithTrust, PlatformTrustStore};
use net_cert_s5::cert_issuer_source_aia::{CertIssuerSource, CertIssuerSourceRequest};

/// A slot of the default module list, by its place in that list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotId(pub usize);

/// `CK_OBJECT_HANDLE`. A missing object is `None`, not `CK_INVALID_HANDLE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjectHandle(pub u64);

/// The SSL trust flags of a certificate: `SEC_GET_TRUST_FLAGS(&trust, trustSSL)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SslTrustFlags {
    /// `CERTDB_TERMINAL_RECORD`.
    pub terminal_record: bool,
    /// `CERTDB_TRUSTED`.
    pub trusted: bool,
    /// `CERTDB_TRUSTED_CA`.
    pub trusted_ca: bool,
}

/// The NSS calls that the trust store makes. A real implementation calls NSS;
/// tests use an in-memory fake.
pub trait Nss {
    /// `CERTCertificate*`, a reference-counted handle in NSS.
    type Cert: Clone;

    /// `PK11_IsPresent`.
    fn is_present(&self, slot: SlotId) -> bool;

    /// `PK11_HasRootCerts`.
    fn has_root_certs(&self, slot: SlotId) -> bool;

    /// Every slot of every module of `SECMOD_GetDefaultModuleList`, in order.
    fn default_module_slots(&self) -> Vec<SlotId>;

    /// `PK11_FindCertInSlot(slot, cert, nullptr)`. `None` is
    /// `CK_INVALID_HANDLE`.
    fn find_cert_in_slot(&self, slot: SlotId, cert: &Self::Cert) -> Option<ObjectHandle>;

    /// `PK11_HasAttributeSet(slot, handle, CKA_NSS_MOZILLA_CA_POLICY, false) ==
    /// CK_TRUE`.
    fn has_mozilla_ca_policy_attribute(&self, slot: SlotId, handle: ObjectHandle) -> bool;

    /// `PK11_ListCerts(PK11CertListUnique, nullptr)`. `None` if NSS returns null.
    fn list_certs_unique(&self) -> Option<Vec<Self::Cert>>;

    /// `CERT_GetCertTrust`. `None` if it does not return `SECSuccess`. Only the
    /// SSL trust flags are read.
    fn cert_trust_ssl(&self, cert: &Self::Cert) -> Option<SslTrustFlags>;

    /// `CERT_FindCertByDERCert(CERT_GetDefaultCertDB(), der)`.
    fn find_cert_by_der(&self, der: &[u8]) -> Option<Self::Cert>;

    /// `CERT_CreateSubjectCertList` on the default certificate database, with
    /// `validOnly` false, for the subject `subject` (the original issuer bytes).
    /// `None` is a null list, which the C++ treats as no certificates.
    fn subject_certs(&self, subject: &[u8]) -> Option<Vec<Self::Cert>>;

    /// `x509_util::CERTCertificateAsSpan`: the DER bytes of a certificate.
    fn cert_der(&self, cert: &Self::Cert) -> Vec<u8>;

    /// `CERT_IsUserCert`.
    fn is_user_cert(&self, cert: &Self::Cert) -> bool;
}

/// `bssl::CertificateTrust` and the constructors that the C++ chains. The
/// anchor variants are built with `WithEnforceAnchorConstraints()` and
/// `WithEnforceAnchorExpiry()`, and that is the implementation's job.
pub trait NssTrustValues: Sized {
    /// `CertificateTrust::ForUnspecified()`.
    fn unspecified() -> Self;
    /// `CertificateTrust::ForDistrusted()`.
    fn distrusted() -> Self;
    /// `ForTrustAnchorOrLeaf()` with `WithEnforceAnchorConstraints()` and
    /// `WithEnforceAnchorExpiry()`.
    fn trust_anchor_or_leaf() -> Self;
    /// `ForTrustAnchor()` with `WithEnforceAnchorConstraints()` and
    /// `WithEnforceAnchorExpiry()`.
    fn trust_anchor() -> Self;
    /// `ForTrustedLeaf()`.
    fn trusted_leaf() -> Self;
    /// `HasUnspecifiedTrust()`.
    fn has_unspecified_trust(&self) -> bool;
}

/// The parts of `bssl::ParsedCertificate` that the trust store reads.
pub trait NssParsedCertificate {
    /// `der_cert()`.
    fn der_cert(&self) -> &[u8];
    /// `tbs().issuer_tlv`: the issuer name as it is encoded in the certificate.
    fn issuer_tlv(&self) -> &[u8];
}

/// `bssl::ParsedCertificate::Create`. Returns `None` on a parse error.
pub trait CertificateParser<P> {
    fn parse(&self, der: &[u8]) -> Option<Arc<P>>;
}

/// `TrustStoreNSS::ListCertsResult`: a certificate that is not in the NSS
/// roots, and its trust.
pub struct ListCertsResult<C, T> {
    pub cert: C,
    pub trust: T,
}

/// `TrustStoreNSS`: a trust store that uses NSS to find trust anchors.
pub struct TrustStoreNSS<N: Nss, P, T> {
    nss: N,
    parser: Rc<dyn CertificateParser<P>>,
    root_cert_slots: OnceCell<Vec<SlotId>>,
    _trust: PhantomData<T>,
}

impl<N, P, T> TrustStoreNSS<N, P, T>
where
    N: Nss,
    P: NssParsedCertificate,
    T: NssTrustValues,
{
    /// `TrustStoreNSS()`: finds the anchors that are trusted for SSL server
    /// auth. The trust of the built-in roots slot with the Mozilla CA policy
    /// attribute is not used.
    pub fn new(nss: N, parser: Rc<dyn CertificateParser<P>>) -> Self {
        Self {
            nss,
            parser,
            root_cert_slots: OnceCell::new(),
            _trust: PhantomData,
        }
    }

    /// `InitializeRootCertSlots`: the slots that are present and have root
    /// certificates, in the order of the module list.
    fn root_cert_slots(&self) -> &[SlotId] {
        self.root_cert_slots.get_or_init(|| {
            self.nss
                .default_module_slots()
                .into_iter()
                .filter(|&slot| self.nss.is_present(slot) && self.nss.has_root_certs(slot))
                .collect()
        })
    }

    /// `IsMozillaCaPolicyProvided`.
    fn is_mozilla_ca_policy_provided(&self, slot: SlotId, handle: ObjectHandle) -> bool {
        self.nss.has_root_certs(slot) && self.nss.has_mozilla_ca_policy_attribute(slot, handle)
    }

    /// `IsCertInNSSRoots`: whether one of the root slots holds `cert` with the
    /// Mozilla CA policy.
    fn is_cert_in_nss_roots(&self, cert: &N::Cert) -> bool {
        for &slot in self.root_cert_slots() {
            if self.nss.is_present(slot) {
                if let Some(handle) = self.nss.find_cert_in_slot(slot, cert) {
                    if self.is_mozilla_ca_policy_provided(slot, handle) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// `TrustStoreNSS::SyncGetIssuersOf`. The issuers are appended to `issuers`.
    /// The name is the original issuer bytes of `cert`, not a normalized copy,
    /// because NSS compares names less thoroughly than the normalization does.
    pub fn sync_get_issuers_of(&self, cert: &P, issuers: &mut Vec<Arc<P>>) {
        let Some(found_certs) = self.nss.subject_certs(cert.issuer_tlv()) else {
            return;
        };
        for nss_cert in &found_certs {
            let der = self.nss.cert_der(nss_cert);
            // A certificate that fails to parse is logged and skipped by the C++.
            if let Some(parsed) = self.parser.parse(&der) {
                issuers.push(parsed);
            }
        }
    }

    /// `TrustStoreNSS::GetTrust`.
    pub fn get_trust(&self, cert: &P) -> T {
        let Some(nss_cert) = self.nss.find_cert_by_der(cert.der_cert()) else {
            return T::unspecified();
        };
        // CERT_FindCertByDERCert may return a different certificate with the
        // same issuer and serial. The trust record is used only for the same one.
        if self.nss.cert_der(&nss_cert) != cert.der_cert() {
            return T::unspecified();
        }
        self.get_trust_ignoring_system_trust(&nss_cert)
    }

    /// `TrustStoreNSS::GetTrustIgnoringSystemTrust`.
    fn get_trust_ignoring_system_trust(&self, nss_cert: &N::Cert) -> T {
        // Without any trust settings there is nothing more to do.
        let Some(flags) = self.nss.cert_trust_ssl(nss_cert) else {
            return T::unspecified();
        };
        if self.is_cert_in_nss_roots(nss_cert) {
            return T::unspecified();
        }
        Self::get_trust_for_nss_trust(flags)
    }

    /// `TrustStoreNSS::GetTrustForNSSTrust`.
    pub fn get_trust_for_nss_trust(flags: SslTrustFlags) -> T {
        // Distrusted: a terminal record that is neither a trusted CA nor trusted.
        if flags.terminal_record && !flags.trusted_ca && !flags.trusted {
            return T::distrusted();
        }
        let is_trusted_ca = flags.trusted_ca;
        let is_trusted_leaf = flags.terminal_record && flags.trusted;
        if is_trusted_ca && is_trusted_leaf {
            T::trust_anchor_or_leaf()
        } else if is_trusted_ca {
            T::trust_anchor()
        } else if is_trusted_leaf {
            T::trusted_leaf()
        } else {
            T::unspecified()
        }
    }

    /// `TrustStoreNSS::ListCertsIgnoringNSSRootsImpl`.
    fn list_certs_ignoring_nss_roots_impl(&self) -> Vec<ListCertsResult<N::Cert, T>> {
        // PK11_ListCerts can return null, for example when the token that backs
        // a slot is gone. That is treated as no certificates.
        let Some(certs) = self.nss.list_certs_unique() else {
            return Vec::new();
        };
        let mut results = Vec::new();
        for cert in certs {
            if self.is_cert_in_nss_roots(&cert) {
                continue;
            }
            let trust = match self.nss.cert_trust_ssl(&cert) {
                Some(flags) => Self::get_trust_for_nss_trust(flags),
                None => T::unspecified(),
            };
            results.push(ListCertsResult { cert, trust });
        }
        results
    }
}

impl<N, P, T> PlatformTrustStore for TrustStoreNSS<N, P, T>
where
    N: Nss,
    P: NssParsedCertificate,
    T: NssTrustValues,
{
    type Trust = T;

    /// `TrustStoreNSS::GetAllUserAddedCerts`. A user certificate with no trust
    /// setting is skipped. Other user certificates are listed with their trust.
    fn get_all_user_added_certs(&mut self) -> Vec<CertWithTrust<T>> {
        let mut user_added_certs = Vec::new();
        for result in self.list_certs_ignoring_nss_roots_impl() {
            if result.trust.has_unspecified_trust() && self.nss.is_user_cert(&result.cert) {
                continue;
            }
            user_added_certs.push(CertWithTrust::new(
                self.nss.cert_der(&result.cert),
                result.trust,
            ));
        }
        user_added_certs
    }
}

/// `bssl::CertIssuerSource`. The NSS source is synchronous: it never returns
/// a request, so an asynchronous lookup has nothing to fetch.
impl<N, P, T> CertIssuerSource<P> for TrustStoreNSS<N, P, T>
where
    N: Nss,
    P: NssParsedCertificate,
    T: NssTrustValues,
{
    fn sync_get_issuers_of(&self, cert: &P, issuers: &mut Vec<Arc<P>>) {
        TrustStoreNSS::sync_get_issuers_of(self, cert, issuers);
    }

    fn async_get_issuers_of(&self, _cert: &P) -> Option<Box<dyn CertIssuerSourceRequest<P>>> {
        None
    }
}

#[cfg(test)]
mod nss_tests;

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// The trust values that the fake uses. Each one is a `CertificateTrust`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Trust {
        Unspecified,
        Distrusted,
        Anchor,
        AnchorOrLeaf,
        Leaf,
    }

    impl NssTrustValues for Trust {
        fn unspecified() -> Self {
            Trust::Unspecified
        }
        fn distrusted() -> Self {
            Trust::Distrusted
        }
        fn trust_anchor_or_leaf() -> Self {
            Trust::AnchorOrLeaf
        }
        fn trust_anchor() -> Self {
            Trust::Anchor
        }
        fn trusted_leaf() -> Self {
            Trust::Leaf
        }
        fn has_unspecified_trust(&self) -> bool {
            *self == Trust::Unspecified
        }
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct FakeCert {
        der: Vec<u8>,
        issuer: Vec<u8>,
        user: bool,
        trust: Option<SslTrustFlags>,
    }

    /// `ParsedCertificate` of the fake: the DER and the issuer bytes.
    #[derive(Debug)]
    struct Parsed {
        der: Vec<u8>,
        issuer: Vec<u8>,
    }

    impl NssParsedCertificate for Parsed {
        fn der_cert(&self) -> &[u8] {
            &self.der
        }
        fn issuer_tlv(&self) -> &[u8] {
            &self.issuer
        }
    }

    /// Parses any DER that does not start with 0xFF. The issuer is the second
    /// byte, which is how the fake certificates record it.
    struct FakeParser;

    impl CertificateParser<Parsed> for FakeParser {
        fn parse(&self, der: &[u8]) -> Option<Arc<Parsed>> {
            if der.first() == Some(&0xFF) {
                return None;
            }
            Some(Arc::new(Parsed {
                der: der.to_vec(),
                issuer: der.get(1..2).unwrap_or(&[]).to_vec(),
            }))
        }
    }

    /// A slot of the fake: whether it is present, whether it has root
    /// certificates, and the certificates it holds with their Mozilla policy.
    #[derive(Default)]
    struct FakeSlot {
        present: bool,
        root_certs: bool,
        objects: Vec<(Vec<u8>, u64, bool)>,
    }

    #[derive(Default)]
    struct FakeNss {
        slots: Vec<FakeSlot>,
        certs: Vec<FakeCert>,
        list_is_null: bool,
        calls: RefCell<usize>,
    }

    impl Nss for FakeNss {
        type Cert = FakeCert;

        fn is_present(&self, slot: SlotId) -> bool {
            self.slots.get(slot.0).is_some_and(|s| s.present)
        }

        fn has_root_certs(&self, slot: SlotId) -> bool {
            self.slots.get(slot.0).is_some_and(|s| s.root_certs)
        }

        fn default_module_slots(&self) -> Vec<SlotId> {
            (0..self.slots.len()).map(SlotId).collect()
        }

        fn find_cert_in_slot(&self, slot: SlotId, cert: &FakeCert) -> Option<ObjectHandle> {
            let slot = self.slots.get(slot.0)?;
            slot.objects
                .iter()
                .find(|(der, _, _)| *der == cert.der)
                .map(|(_, handle, _)| ObjectHandle(*handle))
        }

        fn has_mozilla_ca_policy_attribute(&self, slot: SlotId, handle: ObjectHandle) -> bool {
            self.slots.get(slot.0).is_some_and(|s| {
                s.objects
                    .iter()
                    .any(|(_, h, policy)| *h == handle.0 && *policy)
            })
        }

        fn list_certs_unique(&self) -> Option<Vec<FakeCert>> {
            *self.calls.borrow_mut() += 1;
            if self.list_is_null {
                return None;
            }
            Some(self.certs.clone())
        }

        fn cert_trust_ssl(&self, cert: &FakeCert) -> Option<SslTrustFlags> {
            cert.trust
        }

        fn find_cert_by_der(&self, der: &[u8]) -> Option<FakeCert> {
            self.certs.iter().find(|c| c.der == der).cloned()
        }

        fn subject_certs(&self, subject: &[u8]) -> Option<Vec<FakeCert>> {
            Some(
                self.certs
                    .iter()
                    .filter(|c| c.issuer == subject)
                    .cloned()
                    .collect(),
            )
        }

        fn cert_der(&self, cert: &FakeCert) -> Vec<u8> {
            cert.der.clone()
        }

        fn is_user_cert(&self, cert: &FakeCert) -> bool {
            cert.user
        }
    }

    /// A DER-like byte string: the first byte names the certificate, the second
    /// is its issuer.
    fn cert(name: u8, issuer: u8, user: bool, trust: Option<SslTrustFlags>) -> FakeCert {
        FakeCert {
            der: vec![name, issuer],
            issuer: vec![issuer],
            user,
            trust,
        }
    }

    fn parsed(name: u8, issuer: u8) -> Parsed {
        Parsed {
            der: vec![name, issuer],
            issuer: vec![issuer],
        }
    }

    fn store(nss: FakeNss) -> TrustStoreNSS<FakeNss, Parsed, Trust> {
        TrustStoreNSS::new(nss, Rc::new(FakeParser))
    }

    const CA: SslTrustFlags = SslTrustFlags {
        terminal_record: false,
        trusted: false,
        trusted_ca: true,
    };
    const LEAF: SslTrustFlags = SslTrustFlags {
        terminal_record: true,
        trusted: true,
        trusted_ca: false,
    };
    const DISTRUSTED: SslTrustFlags = SslTrustFlags {
        terminal_record: true,
        trusted: false,
        trusted_ca: false,
    };

    #[test]
    fn trust_flags_map_to_trust_values() {
        let both = SslTrustFlags {
            terminal_record: true,
            trusted: true,
            trusted_ca: true,
        };
        assert_eq!(
            TrustStoreNSS::<FakeNss, Parsed, Trust>::get_trust_for_nss_trust(DISTRUSTED),
            Trust::Distrusted
        );
        assert_eq!(
            TrustStoreNSS::<FakeNss, Parsed, Trust>::get_trust_for_nss_trust(CA),
            Trust::Anchor
        );
        assert_eq!(
            TrustStoreNSS::<FakeNss, Parsed, Trust>::get_trust_for_nss_trust(LEAF),
            Trust::Leaf
        );
        assert_eq!(
            TrustStoreNSS::<FakeNss, Parsed, Trust>::get_trust_for_nss_trust(both),
            Trust::AnchorOrLeaf
        );
        assert_eq!(
            TrustStoreNSS::<FakeNss, Parsed, Trust>::get_trust_for_nss_trust(
                SslTrustFlags::default()
            ),
            Trust::Unspecified
        );
        // A trusted flag without the terminal record is not a trusted leaf.
        let trusted_only = SslTrustFlags {
            terminal_record: false,
            trusted: true,
            trusted_ca: false,
        };
        assert_eq!(
            TrustStoreNSS::<FakeNss, Parsed, Trust>::get_trust_for_nss_trust(trusted_only),
            Trust::Unspecified
        );
    }

    #[test]
    fn unknown_cert_is_unspecified() {
        let store = store(FakeNss::default());
        assert_eq!(store.get_trust(&parsed(1, 2)), Trust::Unspecified);
    }

    #[test]
    fn cert_with_a_different_der_is_unspecified() {
        // Same issuer and serial in the database, different bytes.
        let nss = FakeNss {
            certs: vec![FakeCert {
                der: vec![1, 2, 9],
                issuer: vec![2],
                user: true,
                trust: Some(CA),
            }],
            ..Default::default()
        };
        let store = store(nss);
        assert_eq!(store.get_trust(&parsed(1, 2)), Trust::Unspecified);
    }

    #[test]
    fn user_trust_is_used_for_a_cert_that_is_not_a_root() {
        let nss = FakeNss {
            certs: vec![cert(1, 2, true, Some(CA))],
            ..Default::default()
        };
        let store = store(nss);
        assert_eq!(store.get_trust(&parsed(1, 2)), Trust::Anchor);
    }

    #[test]
    fn system_root_is_ignored_when_the_root_slot_has_the_mozilla_policy() {
        let nss = FakeNss {
            slots: vec![FakeSlot {
                present: true,
                root_certs: true,
                objects: vec![(vec![1, 2], 7, true)],
            }],
            certs: vec![cert(1, 2, false, Some(CA))],
            ..Default::default()
        };
        let store = store(nss);
        assert_eq!(store.get_trust(&parsed(1, 2)), Trust::Unspecified);
    }

    #[test]
    fn root_slot_without_the_policy_does_not_hide_the_trust() {
        let nss = FakeNss {
            slots: vec![FakeSlot {
                present: true,
                root_certs: true,
                objects: vec![(vec![1, 2], 7, false)],
            }],
            certs: vec![cert(1, 2, false, Some(CA))],
            ..Default::default()
        };
        let store = store(nss);
        assert_eq!(store.get_trust(&parsed(1, 2)), Trust::Anchor);
    }

    #[test]
    fn absent_root_slot_is_not_searched() {
        let nss = FakeNss {
            slots: vec![FakeSlot {
                present: false,
                root_certs: true,
                objects: vec![(vec![1, 2], 7, true)],
            }],
            certs: vec![cert(1, 2, false, Some(CA))],
            ..Default::default()
        };
        let store = store(nss);
        assert_eq!(store.get_trust(&parsed(1, 2)), Trust::Anchor);
    }

    #[test]
    fn user_added_certs_skip_builtin_roots_and_untrusted_user_certs() {
        let nss = FakeNss {
            slots: vec![FakeSlot {
                present: true,
                root_certs: true,
                objects: vec![(vec![1, 2], 7, true)],
            }],
            certs: vec![
                cert(1, 2, false, Some(CA)),
                cert(3, 4, true, None),
                cert(5, 6, true, Some(LEAF)),
                cert(7, 8, false, Some(DISTRUSTED)),
            ],
            ..Default::default()
        };
        let mut store = store(nss);
        let certs = store.get_all_user_added_certs();
        assert_eq!(
            certs,
            vec![
                CertWithTrust::new(vec![5, 6], Trust::Leaf),
                CertWithTrust::new(vec![7, 8], Trust::Distrusted),
            ]
        );
    }

    #[test]
    fn null_cert_list_gives_no_user_certs() {
        let nss = FakeNss {
            list_is_null: true,
            certs: vec![cert(1, 2, true, Some(CA))],
            ..Default::default()
        };
        let mut store = store(nss);
        assert!(store.get_all_user_added_certs().is_empty());
    }

    #[test]
    fn issuers_are_parsed_and_failing_ones_are_skipped() {
        let nss = FakeNss {
            certs: vec![
                cert(10, 2, false, None),
                FakeCert {
                    der: vec![0xFF, 2],
                    issuer: vec![2],
                    user: false,
                    trust: None,
                },
                cert(11, 3, false, None),
            ],
            ..Default::default()
        };
        let store = store(nss);
        let mut issuers = Vec::new();
        store.sync_get_issuers_of(&parsed(1, 2), &mut issuers);
        let ders: Vec<Vec<u8>> = issuers.iter().map(|p| p.der.clone()).collect();
        assert_eq!(ders, vec![vec![10, 2]]);
    }
}
