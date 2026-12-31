// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `net/cert/internal/trust_store_nss_unittest.cc`, and of the typed
//! suites `CertIssuerSourceSyncTest` and `CertIssuerSourceSyncNotNormalizedTest`
//! of `net/cert/internal/cert_issuer_source_sync_unittest.h`.
//!
//! The NSS databases of the C++ tests are replaced by [`Db`], an in-memory
//! model of the NSS calls that the trust store makes: token slots, certificate
//! records with their trust, temporary certificates, and the Mozilla CA policy
//! attribute of the built-in roots. The certificates are the ones that the C++
//! tests read from `net/data`; they are copied into `testdata/`.
//!
//! The built-in root is not the one that `GetAnNssBuiltinSslTrustedRoot()`
//! finds in the NSS module, because that module is not in this tree. It is a
//! certificate from `net/data/ssl/certificates/root_ca_cert.pem` that is
//! placed in the built-in roots slot, with the SSL CA trust of a built-in root.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::strings::base64_decode;
use net_cert_s4::platform_trust_store::PlatformTrustStore;
use net_cert_s5::cert_issuer_source_aia::CertIssuerSource;

use super::{
    CertificateParser, Nss, NssParsedCertificate, NssTrustValues, ObjectHandle, SlotId,
    SslTrustFlags, TrustStoreNSS,
};

const OLD_CHAIN: &str = include_str!("testdata/oldchain.pem");
const LONG_ROLLOVER_CHAIN: &str = include_str!("testdata/longrolloverchain.pem");
const CLIENT_1: &str = include_str!("testdata/client_1.pem");
const BUILTIN_ROOT: &str = include_str!("testdata/root_ca_cert.pem");
const CI_ROOT: &str = include_str!("testdata/cert_issuer/root.pem");
const CI_I1_1: &str = include_str!("testdata/cert_issuer/i1_1.pem");
const CI_I1_2: &str = include_str!("testdata/cert_issuer/i1_2.pem");
const CI_I2: &str = include_str!("testdata/cert_issuer/i2.pem");
const CI_I3_1: &str = include_str!("testdata/cert_issuer/i3_1.pem");
const CI_I3_2: &str = include_str!("testdata/cert_issuer/i3_2.pem");
const CI_C1: &str = include_str!("testdata/cert_issuer/c1.pem");
const CI_C2: &str = include_str!("testdata/cert_issuer/c2.pem");
const CI_D: &str = include_str!("testdata/cert_issuer/d.pem");
const CI_E1: &str = include_str!("testdata/cert_issuer/e1.pem");
const CI_E2: &str = include_str!("testdata/cert_issuer/e2.pem");

/// The slot of the built-in roots, which is the only slot of the default module
/// list that has root certificates.
const ROOT_SLOT: usize = 0;
/// `test_nssdb_`.
const TEST_SLOT: usize = 1;
/// `first_test_nssdb_`.
const FIRST_TEST_SLOT: usize = 2;

/// `bssl::CertificateTrust`, as far as these tests look at it.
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

/// `bssl::CertificateTrustType`, as the tests set it.
#[derive(Clone, Copy, Debug)]
enum TrustType {
    Distrusted,
    Unspecified,
    TrustedAnchor,
    TrustedLeaf,
    TrustedAnchorOrLeaf,
}

impl TrustType {
    /// `TrustTypeToNSSTrust`. The three booleans are the terminal record,
    /// trusted and trusted CA bits of the SSL trust.
    fn flags(self) -> SslTrustFlags {
        match self {
            TrustType::Distrusted => TERMINAL,
            TrustType::Unspecified => SslTrustFlags::default(),
            TrustType::TrustedAnchor => TRUSTED_CA,
            TrustType::TrustedLeaf => TRUSTED_LEAF,
            TrustType::TrustedAnchorOrLeaf => ANCHOR_OR_LEAF,
        }
    }
}

/// `CERTDB_TERMINAL_RECORD`: a distrusted certificate.
const TERMINAL: SslTrustFlags = SslTrustFlags {
    terminal_record: true,
    trusted: false,
    trusted_ca: false,
};

/// `CERTDB_TRUSTED_CA | CERTDB_VALID_CA`.
const TRUSTED_CA: SslTrustFlags = SslTrustFlags {
    terminal_record: false,
    trusted: false,
    trusted_ca: true,
};

/// `CERTDB_TRUSTED | CERTDB_TERMINAL_RECORD`.
const TRUSTED_LEAF: SslTrustFlags = SslTrustFlags {
    terminal_record: true,
    trusted: true,
    trusted_ca: false,
};

/// `CERTDB_TRUSTED_CA | CERTDB_VALID_CA | CERTDB_TRUSTED | CERTDB_TERMINAL_RECORD`.
const ANCHOR_OR_LEAF: SslTrustFlags = SslTrustFlags {
    terminal_record: true,
    trusted: true,
    trusted_ca: true,
};

/// The issuer and the DER of a certificate. The C++ `ParsedCertificate`.
#[derive(Debug, PartialEq, Eq)]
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

/// One DER element at the start of some bytes.
struct Element<'a> {
    tag: u8,
    /// The header and the content.
    whole: &'a [u8],
    content: &'a [u8],
    /// The bytes after the element.
    rest: &'a [u8],
}

/// Reads the DER element at the start of `input`. Lengths of up to four bytes
/// are read, and a length that runs past the input is an error.
fn read_element(input: &[u8]) -> Option<Element<'_>> {
    let tag = *input.first()?;
    let first_length = *input.get(1)?;
    let (length, header) = if first_length < 0x80 {
        (usize::from(first_length), 2)
    } else {
        let count = usize::from(first_length & 0x7f);
        if count == 0 || count > 4 {
            return None;
        }
        let bytes = input.get(2..2 + count)?;
        let length = bytes
            .iter()
            .fold(0usize, |acc, &byte| (acc << 8) | usize::from(byte));
        (length, 2 + count)
    };
    let end = header.checked_add(length)?;
    let whole = input.get(..end)?;
    Some(Element {
        tag,
        whole,
        content: whole.get(header..)?,
        rest: input.get(end..)?,
    })
}

/// The issuer and the subject names of a certificate, as their whole TLVs. The
/// fields before the issuer are the optional version, the serial number and
/// the signature algorithm. The validity comes between the two names.
fn name_tlvs(der: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let certificate = read_element(der)?;
    if certificate.tag != 0x30 {
        return None;
    }
    let tbs = read_element(certificate.content)?;
    if tbs.tag != 0x30 {
        return None;
    }
    let mut element = read_element(tbs.content)?;
    if element.tag == 0xa0 {
        // The version is explicitly tagged.
        element = read_element(element.rest)?;
    }
    if element.tag != 0x02 {
        return None;
    }
    let signature = read_element(element.rest)?;
    if signature.tag != 0x30 {
        return None;
    }
    let issuer = read_element(signature.rest)?;
    if issuer.tag != 0x30 {
        return None;
    }
    let validity = read_element(issuer.rest)?;
    if validity.tag != 0x30 {
        return None;
    }
    let subject = read_element(validity.rest)?;
    if subject.tag != 0x30 {
        return None;
    }
    Some((issuer.whole.to_vec(), subject.whole.to_vec()))
}

/// `ParsedCertificate::Create` for the test certificates.
struct DerParser;

impl CertificateParser<Parsed> for DerParser {
    fn parse(&self, der: &[u8]) -> Option<Arc<Parsed>> {
        let (issuer, _) = name_tlvs(der)?;
        Some(Arc::new(Parsed {
            der: der.to_vec(),
            issuer,
        }))
    }
}

/// A certificate of the NSS database: its DER and issuer, whether it is in a
/// token and whether it is a temporary object, its trust record and whether it
/// is a user certificate.
#[derive(Clone, Debug)]
struct Record {
    der: Vec<u8>,
    subject: Vec<u8>,
    in_token: bool,
    temporary: bool,
    user: bool,
    trust: Option<SslTrustFlags>,
}

/// An object of a slot.
#[derive(Clone, Debug)]
struct Object {
    der: Vec<u8>,
    handle: u64,
    mozilla_policy: bool,
}

/// The NSS state of a test: the certificate records and the slots.
#[derive(Default)]
struct Db {
    records: Vec<Record>,
    slots: Vec<Vec<Object>>,
    next_handle: u64,
}

impl Db {
    /// A database with the built-in roots slot and `user_slots` user slots.
    fn new(user_slots: usize) -> Self {
        Self {
            records: Vec::new(),
            slots: vec![Vec::new(); 1 + user_slots],
            next_handle: 1,
        }
    }

    fn find(&self, der: &[u8]) -> Option<&Record> {
        self.records.iter().find(|record| record.der == der)
    }

    fn record_index(&mut self, der: &[u8]) -> usize {
        match self.records.iter().position(|record| record.der == der) {
            Some(index) => index,
            None => {
                let subject = name_tlvs(der)
                    .map(|(_, subject)| subject)
                    .unwrap_or_default();
                self.records.push(Record {
                    der: der.to_vec(),
                    subject,
                    in_token: false,
                    temporary: false,
                    user: false,
                    trust: None,
                });
                self.records.len() - 1
            }
        }
    }

    /// `PK11_ImportCert`: the certificate becomes an object of `slot`. A
    /// certificate in a user slot is a user certificate.
    fn import(&mut self, slot: usize, der: &[u8], mozilla_policy: bool) {
        let index = self.record_index(der);
        let handle = self.next_handle;
        self.next_handle += 1;
        let record = &mut self.records[index];
        record.in_token = true;
        record.user |= slot != ROOT_SLOT;
        self.slots[slot].push(Object {
            der: der.to_vec(),
            handle,
            mozilla_policy,
        });
    }

    /// `CreateCERTCertificateFromBytes`: a temporary certificate, which is
    /// found by name while it is held.
    fn add_temporary(&mut self, der: &[u8]) {
        let index = self.record_index(der);
        self.records[index].temporary = true;
    }

    /// `CERT_ChangeCertTrust`. The certificate must be in the database.
    fn set_trust(&mut self, der: &[u8], flags: SslTrustFlags) {
        let index = self
            .records
            .iter()
            .position(|record| record.der == der)
            .expect("the certificate is in the database");
        self.records[index].trust = Some(flags);
    }
}

/// The NSS calls of the trust store, on a shared [`Db`]. A certificate is its
/// DER, which identifies it in the database.
#[derive(Clone)]
struct FakeNss {
    db: Rc<RefCell<Db>>,
}

impl Nss for FakeNss {
    type Cert = Vec<u8>;

    fn is_present(&self, slot: SlotId) -> bool {
        slot.0 < self.db.borrow().slots.len()
    }

    fn has_root_certs(&self, slot: SlotId) -> bool {
        slot.0 == ROOT_SLOT
    }

    fn default_module_slots(&self) -> Vec<SlotId> {
        vec![SlotId(ROOT_SLOT)]
    }

    fn find_cert_in_slot(&self, slot: SlotId, cert: &Vec<u8>) -> Option<ObjectHandle> {
        let db = self.db.borrow();
        db.slots
            .get(slot.0)?
            .iter()
            .find(|object| object.der == *cert)
            .map(|object| ObjectHandle(object.handle))
    }

    fn has_mozilla_ca_policy_attribute(&self, slot: SlotId, handle: ObjectHandle) -> bool {
        let db = self.db.borrow();
        db.slots.get(slot.0).is_some_and(|objects| {
            objects
                .iter()
                .any(|object| object.handle == handle.0 && object.mozilla_policy)
        })
    }

    fn list_certs_unique(&self) -> Option<Vec<Vec<u8>>> {
        let db = self.db.borrow();
        Some(
            db.records
                .iter()
                .filter(|record| record.in_token)
                .map(|record| record.der.clone())
                .collect(),
        )
    }

    fn cert_trust_ssl(&self, cert: &Vec<u8>) -> Option<SslTrustFlags> {
        self.db.borrow().find(cert)?.trust
    }

    fn find_cert_by_der(&self, der: &[u8]) -> Option<Vec<u8>> {
        self.db.borrow().find(der).map(|record| record.der.clone())
    }

    fn subject_certs(&self, subject: &[u8]) -> Option<Vec<Vec<u8>>> {
        let db = self.db.borrow();
        Some(
            db.records
                .iter()
                .filter(|record| (record.in_token || record.temporary) && record.subject == subject)
                .map(|record| record.der.clone())
                .collect(),
        )
    }

    fn cert_der(&self, cert: &Vec<u8>) -> Vec<u8> {
        cert.clone()
    }

    fn is_user_cert(&self, cert: &Vec<u8>) -> bool {
        self.db
            .borrow()
            .find(cert)
            .is_some_and(|record| record.user)
    }
}

/// The DER of every certificate in a PEM file, in order.
fn pem_certs(text: &str) -> Vec<Vec<u8>> {
    let mut certs = Vec::new();
    let mut body = String::new();
    let mut in_certificate = false;
    for line in text.lines() {
        if line == "-----BEGIN CERTIFICATE-----" {
            in_certificate = true;
            body.clear();
        } else if line == "-----END CERTIFICATE-----" {
            in_certificate = false;
            certs.push(base64_decode(&body).expect("the certificate is base64"));
        } else if in_certificate {
            body.push_str(line.trim());
        }
    }
    certs
}

/// The first certificate of a PEM file.
fn pem_cert(text: &str) -> Vec<u8> {
    pem_certs(text).remove(0)
}

fn parsed(der: &[u8]) -> Arc<Parsed> {
    DerParser.parse(der).expect("the certificate parses")
}

/// The DER bytes of the entries of a list, sorted.
fn sorted_der(certs: &[&Arc<Parsed>]) -> Vec<Vec<u8>> {
    let mut ders: Vec<Vec<u8>> = certs.iter().map(|cert| cert.der.clone()).collect();
    ders.sort();
    ders
}

/// `TrustStoreNSSTest`: the chains of `net/data/verify_certificate_chain_unittest`
/// and the built-in root, in a database with a user slot and a second user slot.
struct Fixture {
    db: Rc<RefCell<Db>>,
    store: TrustStoreNSS<FakeNss, Parsed, Trust>,
    system_root: Arc<Parsed>,
    target: Arc<Parsed>,
    oldintermediate: Arc<Parsed>,
    oldroot: Arc<Parsed>,
    newintermediate: Arc<Parsed>,
    newroot: Arc<Parsed>,
    newrootrollover: Arc<Parsed>,
    client: Arc<Parsed>,
    client_der: Vec<u8>,
}

impl Fixture {
    fn new() -> Self {
        let db = Rc::new(RefCell::new(Db::new(2)));

        // The built-in root is SSL trusted, and has the Mozilla CA policy.
        let builtin = pem_cert(BUILTIN_ROOT);
        {
            let mut db = db.borrow_mut();
            db.import(ROOT_SLOT, &builtin, true);
            db.set_trust(&builtin, TRUSTED_CA);
        }

        let old = pem_certs(OLD_CHAIN);
        assert_eq!(old.len(), 3, "the old chain has three certificates");
        let new = pem_certs(LONG_ROLLOVER_CHAIN);
        assert_eq!(
            new.len(),
            5,
            "the long rollover chain has five certificates"
        );
        let client_der = pem_cert(CLIENT_1);

        let store = TrustStoreNSS::new(FakeNss { db: db.clone() }, Rc::new(DerParser));
        Self {
            db,
            store,
            system_root: parsed(&builtin),
            target: parsed(&old[0]),
            oldintermediate: parsed(&old[1]),
            oldroot: parsed(&old[2]),
            newintermediate: parsed(&new[1]),
            newroot: parsed(&new[2]),
            newrootrollover: parsed(&new[3]),
            client: parsed(&client_der),
            client_der,
        }
    }

    /// `AddCertToNSSSlot`.
    fn add_to_slot(&self, cert: &Parsed, slot: usize) {
        self.db.borrow_mut().import(slot, &cert.der, false);
    }

    /// `AddCertToNSSSlotWithTrust`.
    fn add_to_slot_with_trust(&self, cert: &Parsed, slot: usize, trust: TrustType) {
        self.add_to_slot(cert, slot);
        self.change_trust(cert, trust.flags());
    }

    /// `AddCertsToNSS`: the six certificates of the chains, in the test
    /// database, with the checks of the C++.
    fn add_certs_to_nss(&self) {
        for cert in [
            &self.target,
            &self.oldintermediate,
            &self.newintermediate,
            &self.oldroot,
            &self.newroot,
            &self.newrootrollover,
        ] {
            self.add_to_slot(cert, TEST_SLOT);
        }
        self.assert_store_contains(
            &self.target,
            &[&self.newintermediate, &self.oldintermediate],
        );
        self.assert_store_contains(
            &self.newintermediate,
            &[&self.newroot, &self.newrootrollover, &self.oldroot],
        );
        self.assert_store_contains(
            &self.oldintermediate,
            &[&self.newroot, &self.newrootrollover, &self.oldroot],
        );
        self.assert_store_contains(
            &self.newrootrollover,
            &[&self.newroot, &self.newrootrollover, &self.oldroot],
        );
        self.assert_store_contains(
            &self.oldroot,
            &[&self.newroot, &self.newrootrollover, &self.oldroot],
        );
        self.assert_store_contains(
            &self.newroot,
            &[&self.newroot, &self.newrootrollover, &self.oldroot],
        );
    }

    /// `ChangeCertTrust` with the flags of the C++ call.
    fn change_trust(&self, cert: &Parsed, flags: SslTrustFlags) {
        self.db.borrow_mut().set_trust(&cert.der, flags);
    }

    fn trust_cert(&self, cert: &Parsed) {
        self.change_trust(cert, TRUSTED_CA);
    }

    fn trust_server_cert(&self, cert: &Parsed) {
        self.change_trust(cert, TRUSTED_LEAF);
    }

    fn trust_ca_and_server_cert(&self, cert: &Parsed) {
        self.change_trust(cert, ANCHOR_OR_LEAF);
    }

    fn distrust_cert(&self, cert: &Parsed) {
        self.change_trust(cert, TERMINAL);
    }

    /// `GetNSSTrustForCert`: the SSL trust record of a certificate, if it has
    /// one.
    fn nss_trust(&self, cert: &Parsed) -> Option<SslTrustFlags> {
        self.db.borrow().find(&cert.der)?.trust
    }

    /// `TrustStoreContains`: the issuers of `cert` are exactly `expected`.
    fn assert_store_contains(&self, cert: &Parsed, expected: &[&Arc<Parsed>]) {
        let mut matches = Vec::new();
        self.store.sync_get_issuers_of(cert, &mut matches);
        let found: Vec<&Arc<Parsed>> = matches.iter().collect();
        assert_eq!(sorted_der(expected), sorted_der(&found));
    }

    /// `HasTrust`: each certificate has the trust `expected`.
    fn assert_has_trust(&self, certs: &[&Arc<Parsed>], expected: Trust) {
        for cert in certs {
            assert_eq!(self.store.get_trust(cert), expected);
        }
    }

    /// The DER of every certificate that `GetAllUserAddedCerts` returns.
    fn user_added_ders(&mut self) -> Vec<Vec<u8>> {
        self.store
            .get_all_user_added_certs()
            .into_iter()
            .map(|cert| cert.cert_bytes)
            .collect()
    }
}

#[test]
fn certs_not_present() {
    let fx = Fixture::new();
    fx.assert_store_contains(&fx.target, &[]);
    fx.assert_store_contains(&fx.newintermediate, &[]);
    fx.assert_store_contains(&fx.newroot, &[]);
    fx.assert_has_trust(&[&fx.target], Trust::Unspecified);
    fx.assert_has_trust(&[&fx.newintermediate], Trust::Unspecified);
    fx.assert_has_trust(&[&fx.newroot], Trust::Unspecified);
}

#[test]
fn temp_cert_present() {
    let fx = Fixture::new();
    // A temporary certificate is found while it is held.
    fx.db.borrow_mut().add_temporary(&fx.newintermediate.der);
    fx.assert_store_contains(&fx.target, &[&fx.newintermediate]);
    fx.assert_has_trust(&[&fx.target], Trust::Unspecified);
}

#[test]
fn get_all_user_added_certs_ignores_builtin_roots() {
    let mut fx = Fixture::new();
    let builtin = fx.system_root.der.clone();
    for der in fx.user_added_ders() {
        assert_ne!(der, builtin);
    }
}

#[test]
fn get_all_user_added_certs_no_client_certs() {
    let mut fx = Fixture::new();
    fx.add_to_slot(&fx.client, TEST_SLOT);
    for der in fx.user_added_ders() {
        assert_ne!(der, fx.client_der);
    }
}

#[test]
fn get_all_user_added_certs_manual_trust_client_cert() {
    let mut fx = Fixture::new();
    fx.add_to_slot(&fx.client, TEST_SLOT);
    fx.trust_cert(&fx.client);
    assert!(fx.user_added_ders().contains(&fx.client_der));
}

#[test]
fn unknown_cert_ignored() {
    let fx = Fixture::new();
    fx.assert_has_trust(&[&fx.newroot], Trust::Unspecified);
}

#[test]
fn temporary_cert_ignored() {
    let fx = Fixture::new();
    fx.db.borrow_mut().add_temporary(&fx.newroot.der);
    fx.assert_has_trust(&[&fx.newroot], Trust::Unspecified);
}

#[test]
fn user_cert_with_no_trust() {
    let fx = Fixture::new();
    fx.add_certs_to_nss();
    fx.assert_has_trust(&[&fx.newroot], Trust::Unspecified);
}

#[test]
fn user_root_trusted() {
    let fx = Fixture::new();
    fx.add_certs_to_nss();
    fx.trust_cert(&fx.newroot);
    fx.assert_has_trust(&[&fx.newroot], Trust::Anchor);
}

#[test]
fn user_root_distrusted() {
    let fx = Fixture::new();
    fx.add_certs_to_nss();
    fx.distrust_cert(&fx.newroot);
    fx.assert_has_trust(&[&fx.newroot], Trust::Distrusted);
}

#[test]
fn user_trusted_server() {
    let fx = Fixture::new();
    fx.add_certs_to_nss();
    fx.trust_server_cert(&fx.target);
    fx.assert_has_trust(&[&fx.target], Trust::Leaf);
}

#[test]
fn user_trusted_ca_and_server() {
    let fx = Fixture::new();
    fx.add_certs_to_nss();
    fx.trust_ca_and_server_cert(&fx.target);
    fx.assert_has_trust(&[&fx.target], Trust::AnchorOrLeaf);
}

#[test]
fn system_root_cert_ignored() {
    let fx = Fixture::new();
    fx.assert_has_trust(&[&fx.system_root], Trust::Unspecified);
}

#[test]
fn system_root_cert_ignored_when_present_in_user_db() {
    let fx = Fixture::new();
    fx.add_to_slot(&fx.system_root, TEST_SLOT);
    fx.assert_has_trust(&[&fx.system_root], Trust::Unspecified);
}

#[test]
fn user_db_trust_for_system_root_ignored() {
    let mut fx = Fixture::new();
    fx.add_to_slot_with_trust(&fx.system_root, TEST_SLOT, TrustType::TrustedAnchor);
    assert_eq!(fx.nss_trust(&fx.system_root), Some(TRUSTED_CA));
    fx.assert_has_trust(&[&fx.system_root], Trust::Unspecified);
    for der in fx.user_added_ders() {
        assert_ne!(der, fx.system_root.der);
    }
}

#[test]
fn user_db_leaf_trust_for_system_root_ignored() {
    let mut fx = Fixture::new();
    fx.add_to_slot_with_trust(&fx.newroot, TEST_SLOT, TrustType::TrustedAnchor);
    fx.add_to_slot_with_trust(&fx.system_root, TEST_SLOT, TrustType::TrustedLeaf);
    fx.add_to_slot_with_trust(&fx.newintermediate, TEST_SLOT, TrustType::Distrusted);
    assert_eq!(fx.nss_trust(&fx.system_root), Some(TRUSTED_LEAF));
    fx.assert_has_trust(&[&fx.system_root], Trust::Unspecified);
    for der in fx.user_added_ders() {
        assert_ne!(der, fx.system_root.der);
    }
}

#[test]
fn user_db_anchor_and_leaf_trust_for_system_root_ignored() {
    let mut fx = Fixture::new();
    fx.add_to_slot_with_trust(&fx.system_root, TEST_SLOT, TrustType::TrustedAnchorOrLeaf);
    assert_eq!(fx.nss_trust(&fx.system_root), Some(ANCHOR_OR_LEAF));
    fx.assert_has_trust(&[&fx.system_root], Trust::Unspecified);
    for der in fx.user_added_ders() {
        assert_ne!(der, fx.system_root.der);
    }
}

#[test]
fn user_db_distrust_for_system_root_ignored() {
    let mut fx = Fixture::new();
    fx.add_to_slot_with_trust(&fx.system_root, TEST_SLOT, TrustType::Distrusted);
    assert_eq!(fx.nss_trust(&fx.system_root), Some(TERMINAL));
    fx.assert_has_trust(&[&fx.system_root], Trust::Unspecified);
    for der in fx.user_added_ders() {
        assert_ne!(der, fx.system_root.der);
    }
}

#[test]
fn user_db_unspecified_trust_for_system_root_ignored() {
    let mut fx = Fixture::new();
    fx.add_to_slot_with_trust(&fx.system_root, TEST_SLOT, TrustType::Unspecified);
    assert_eq!(
        fx.nss_trust(&fx.system_root),
        Some(SslTrustFlags::default())
    );
    fx.assert_has_trust(&[&fx.system_root], Trust::Unspecified);
    for der in fx.user_added_ders() {
        assert_ne!(der, fx.system_root.der);
    }
}

#[test]
fn certs_present_but_not_trusted() {
    let fx = Fixture::new();
    fx.add_certs_to_nss();
    fx.assert_has_trust(
        &[
            &fx.oldroot,
            &fx.newroot,
            &fx.target,
            &fx.oldintermediate,
            &fx.newintermediate,
            &fx.newrootrollover,
        ],
        Trust::Unspecified,
    );
}

#[test]
fn trusted_ca() {
    let fx = Fixture::new();
    fx.add_certs_to_nss();
    fx.trust_cert(&fx.newroot);
    fx.assert_has_trust(
        &[
            &fx.oldroot,
            &fx.target,
            &fx.oldintermediate,
            &fx.newintermediate,
            &fx.newrootrollover,
        ],
        Trust::Unspecified,
    );
    fx.assert_has_trust(&[&fx.newroot], Trust::Anchor);
}

/// The imposter has the subject of the trusted root, and another key. The
/// rollover pair of `net/data` is such a pair: the old and the new root share a
/// subject and differ in their keys.
#[test]
fn trusted_cert_with_different_key() {
    let fx = Fixture::new();
    fx.add_to_slot_with_trust(&fx.oldroot, TEST_SLOT, TrustType::TrustedAnchor);
    fx.assert_has_trust(&[&fx.oldroot], Trust::Anchor);
    fx.assert_has_trust(&[&fx.newroot], Trust::Unspecified);
    assert_eq!(fx.oldroot.issuer, fx.newroot.issuer);
    assert_ne!(fx.oldroot.der, fx.newroot.der);
}

#[test]
fn distrusted_ca() {
    let fx = Fixture::new();
    fx.add_certs_to_nss();
    fx.distrust_cert(&fx.newroot);
    fx.assert_has_trust(
        &[
            &fx.oldroot,
            &fx.target,
            &fx.oldintermediate,
            &fx.newintermediate,
            &fx.newrootrollover,
        ],
        Trust::Unspecified,
    );
    fx.assert_has_trust(&[&fx.newroot], Trust::Distrusted);
}

#[test]
fn trusted_intermediate() {
    let fx = Fixture::new();
    fx.add_certs_to_nss();
    fx.trust_cert(&fx.newintermediate);
    fx.assert_has_trust(
        &[
            &fx.oldroot,
            &fx.newroot,
            &fx.target,
            &fx.oldintermediate,
            &fx.newrootrollover,
        ],
        Trust::Unspecified,
    );
    fx.assert_has_trust(&[&fx.newintermediate], Trust::Anchor);
}

#[test]
fn distrusted_intermediate() {
    let fx = Fixture::new();
    fx.add_certs_to_nss();
    fx.distrust_cert(&fx.newintermediate);
    fx.assert_has_trust(
        &[
            &fx.oldroot,
            &fx.newroot,
            &fx.target,
            &fx.oldintermediate,
            &fx.newrootrollover,
        ],
        Trust::Unspecified,
    );
    fx.assert_has_trust(&[&fx.newintermediate], Trust::Distrusted);
}

#[test]
fn trusted_server() {
    let fx = Fixture::new();
    fx.add_certs_to_nss();
    fx.trust_server_cert(&fx.target);
    fx.assert_has_trust(
        &[
            &fx.oldroot,
            &fx.newroot,
            &fx.oldintermediate,
            &fx.newintermediate,
            &fx.newrootrollover,
        ],
        Trust::Unspecified,
    );
    fx.assert_has_trust(&[&fx.target], Trust::Leaf);
}

#[test]
fn trusted_ca_and_server() {
    let fx = Fixture::new();
    fx.add_certs_to_nss();
    fx.trust_ca_and_server_cert(&fx.target);
    fx.assert_has_trust(
        &[
            &fx.oldroot,
            &fx.newroot,
            &fx.oldintermediate,
            &fx.newintermediate,
            &fx.newrootrollover,
        ],
        Trust::Unspecified,
    );
    fx.assert_has_trust(&[&fx.target], Trust::AnchorOrLeaf);
}

#[test]
fn multiple_trusted_ca_with_same_subject() {
    let fx = Fixture::new();
    fx.add_certs_to_nss();
    fx.trust_cert(&fx.oldroot);
    fx.trust_cert(&fx.newroot);
    fx.assert_has_trust(
        &[
            &fx.target,
            &fx.oldintermediate,
            &fx.newintermediate,
            &fx.newrootrollover,
        ],
        Trust::Unspecified,
    );
    fx.assert_has_trust(&[&fx.oldroot, &fx.newroot], Trust::Anchor);
}

#[test]
fn differing_trust_ca_with_same_subject() {
    let fx = Fixture::new();
    fx.add_certs_to_nss();
    fx.distrust_cert(&fx.oldroot);
    fx.trust_cert(&fx.newroot);
    fx.assert_has_trust(
        &[
            &fx.target,
            &fx.oldintermediate,
            &fx.newintermediate,
            &fx.newrootrollover,
        ],
        Trust::Unspecified,
    );
    fx.assert_has_trust(&[&fx.oldroot], Trust::Distrusted);
    fx.assert_has_trust(&[&fx.newroot], Trust::Anchor);
}

#[test]
fn get_all_user_added_certs_looks_at_all_slots() {
    let mut fx = Fixture::new();
    fx.add_to_slot_with_trust(&fx.oldroot, FIRST_TEST_SLOT, TrustType::Distrusted);
    fx.add_to_slot_with_trust(&fx.newroot, TEST_SLOT, TrustType::TrustedLeaf);
    let ders = fx.user_added_ders();
    assert!(ders.contains(&fx.newroot.der));
    assert!(ders.contains(&fx.oldroot.der));
}

/// The typed suites of `cert_issuer_source_sync_unittest.h`, run with the
/// trust store as the source. The certificates are those of
/// `net/data/cert_issuer_source_static_unittest`.
struct IssuerFixture {
    db: Rc<RefCell<Db>>,
    store: TrustStoreNSS<FakeNss, Parsed, Trust>,
    root: Arc<Parsed>,
    i1_1: Arc<Parsed>,
    i1_2: Arc<Parsed>,
    i2: Arc<Parsed>,
    i3_1: Arc<Parsed>,
    i3_2: Arc<Parsed>,
    c1: Arc<Parsed>,
    c2: Arc<Parsed>,
    d: Arc<Parsed>,
    e1: Arc<Parsed>,
    e2: Arc<Parsed>,
}

impl IssuerFixture {
    fn new() -> Self {
        let db = Rc::new(RefCell::new(Db::new(1)));
        let store = TrustStoreNSS::new(FakeNss { db: db.clone() }, Rc::new(DerParser));
        Self {
            db,
            store,
            root: parsed(&pem_cert(CI_ROOT)),
            i1_1: parsed(&pem_cert(CI_I1_1)),
            i1_2: parsed(&pem_cert(CI_I1_2)),
            i2: parsed(&pem_cert(CI_I2)),
            i3_1: parsed(&pem_cert(CI_I3_1)),
            i3_2: parsed(&pem_cert(CI_I3_2)),
            c1: parsed(&pem_cert(CI_C1)),
            c2: parsed(&pem_cert(CI_C2)),
            d: parsed(&pem_cert(CI_D)),
            e1: parsed(&pem_cert(CI_E1)),
            e2: parsed(&pem_cert(CI_E2)),
        }
    }

    /// `TrustStoreNSSTestDelegate::AddCert`: the certificate is imported into
    /// the test database.
    fn add_cert(&self, cert: &Parsed) {
        self.db.borrow_mut().import(TEST_SLOT, &cert.der, false);
    }

    fn add_all_certs(&self) {
        for cert in [
            &self.root, &self.i1_1, &self.i1_2, &self.i2, &self.i3_1, &self.i3_2, &self.c1,
            &self.c2, &self.d, &self.e1, &self.e2,
        ] {
            self.add_cert(cert);
        }
    }

    fn source(&self) -> &dyn CertIssuerSource<Parsed> {
        &self.store
    }

    /// `IssuersMatch`: the issuers found for `cert` are `expected`.
    fn issuers_match(&self, cert: &Parsed, expected: &[&Arc<Parsed>]) {
        let mut matches = Vec::new();
        self.source().sync_get_issuers_of(cert, &mut matches);
        let found: Vec<&Arc<Parsed>> = matches.iter().collect();
        assert_eq!(sorted_der(expected), sorted_der(&found));
    }
}

#[test]
fn cert_issuer_source_sync_no_match() {
    let fx = IssuerFixture::new();
    fx.add_cert(&fx.root);
    fx.issuers_match(&fx.c1, &[]);
}

#[test]
fn cert_issuer_source_sync_one_match() {
    let fx = IssuerFixture::new();
    fx.add_all_certs();
    fx.issuers_match(&fx.i1_1, &[&fx.root]);
    fx.issuers_match(&fx.d, &[&fx.i2]);
}

#[test]
fn cert_issuer_source_sync_multiple_matches() {
    let fx = IssuerFixture::new();
    fx.add_all_certs();
    fx.issuers_match(&fx.e1, &[&fx.i3_1, &fx.i3_2]);
    fx.issuers_match(&fx.e2, &[&fx.i3_1, &fx.i3_2]);
}

/// The issuer of a self-issued certificate is the same certificate, if it is
/// in the source.
#[test]
fn cert_issuer_source_sync_self_issued() {
    let fx = IssuerFixture::new();
    fx.add_all_certs();
    fx.issuers_match(&fx.root, &[&fx.root]);
}

/// The NSS source never returns a request, so there is nothing to wait for.
#[test]
fn cert_issuer_source_sync_is_not_async() {
    let fx = IssuerFixture::new();
    fx.add_cert(&fx.i1_1);
    assert!(fx.source().async_get_issuers_of(&fx.c1).is_none());
}

/// `CertIssuerSourceSyncNotNormalizedTest`: without normalization, c1 and c2
/// find their exact issuers.
#[test]
fn cert_issuer_source_sync_not_normalized_one_match_without_normalization() {
    let fx = IssuerFixture::new();
    fx.add_all_certs();
    fx.issuers_match(&fx.c1, &[&fx.i1_1]);
    fx.issuers_match(&fx.c2, &[&fx.i1_2]);
}
