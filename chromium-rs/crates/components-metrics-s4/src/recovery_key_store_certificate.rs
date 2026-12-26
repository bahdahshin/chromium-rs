//! Port of `components/trusted_vault/recovery_key_store_certificate.h` and
//! `.cc`.
//!
//! Two third-party parts are traits that the caller supplies:
//! - [`XmlParser`] and [`XmlReader`] stand for libxml's `XmlReader`, which
//!   reads cert.xml and sig.xml.
//! - [`CertificatePlatform`] stands for BoringSSL's X.509 parser and path
//!   builder, and for the signature checks of `net::x509_util`.
//!
//! The logic that decides which certificates are used is all here.

use chromium_base::strings::base64_decode;
use chromium_base::time::Time;
use components_trusted_vault_s2::securebox::{SecureBoxCrypto, SecureBoxPublicKey};
use crypto_obsolete_s1::sign::SignatureKind;
use net_cert_s2::asn1_util::extract_subject_public_key_from_spki;
use net_ssl_s1::x509_certificate::PublicKeyType;

use crate::root_ca::RECOVERABLE_KEY_STORE_SERVICE_ROOT_CA_CERT;

/// The part of libxml's `XmlReader` that this code uses. The methods keep the
/// meaning of the C++ methods with the same names.
pub trait XmlReader {
    /// `Read()`: moves to the next node. Returns false at the end.
    fn read(&mut self) -> bool;
    /// `Depth()` of the current node.
    fn depth(&self) -> i32;
    /// `IsElement()` for the current node.
    fn is_element(&self) -> bool;
    /// `NodeName()` of the current node.
    fn node_name(&self) -> &str;
    /// `ReadElementContent(&content)`. Returns false on error.
    fn read_element_content(&mut self, content: &mut String) -> bool;
}

/// Loads a document into an [`XmlReader`], as `XmlReader::Load` does.
pub trait XmlParser {
    type Reader: XmlReader;
    fn load(&self, xml: &str) -> Self::Reader;
}

/// The parts of BoringSSL and `net::x509_util` that the chain checks use.
pub trait CertificatePlatform {
    /// `std::shared_ptr<const bssl::ParsedCertificate>`.
    type Certificate: Clone;

    /// `bssl::TrustStoreInMemory`.
    type TrustStore;

    /// `std::make_unique<bssl::TrustStoreInMemory>()`.
    fn new_trust_store(&self) -> Self::TrustStore;

    /// `AddTrustAnchor` of a certificate parsed from `der`, as
    /// `CreateParsedCertificate(CreateCryptoBuffer(der), nullptr)` gives it.
    /// Returns false if `der` does not parse, and then nothing is added.
    fn add_trust_anchor(&self, trust_store: &mut Self::TrustStore, der: &[u8]) -> bool;

    /// `net::x509_util::CreateParsedCertificate(CreateCryptoBuffer(der),
    /// nullptr)`. Returns None if the DER does not parse.
    fn parse_certificate(&self, der: &[u8]) -> Option<Self::Certificate>;

    /// `net::X509Certificate::GetPublicKeyInfo` for the certificate's key.
    fn public_key_type(&self, certificate: &Self::Certificate) -> PublicKeyType;

    /// `has_key_usage() && key_usage().AssertsBit(KEY_USAGE_BIT_DIGITAL_SIGNATURE)`.
    fn has_digital_signature_key_usage(&self, certificate: &Self::Certificate) -> bool;

    /// `tbs().spki_tlv`: the DER of the SubjectPublicKeyInfo.
    fn spki_tlv<'a>(&self, certificate: &'a Self::Certificate) -> &'a [u8];

    /// Builds a path from `certificate` to a trust anchor in `trust_store`,
    /// with the `intermediates` as candidates. The path uses a minimum RSA
    /// modulus of 2048 bits, a strong digest policy, any EKU and
    /// `current_time` as the verification time. Returns true if a valid path
    /// exists. The encoding of `current_time` as a generalized time is done
    /// here, where the C++ `CHECK`s that it succeeds.
    fn build_path(
        &self,
        trust_store: &Self::TrustStore,
        certificate: &Self::Certificate,
        intermediates: &[Self::Certificate],
        current_time: Time,
    ) -> bool;

    /// `net::x509_util::CreateSignatureVerifierWithCertificate` followed by
    /// `Update(data)` and `Finish()`. Returns false if the signature does not
    /// verify.
    fn verify_signature(
        &self,
        kind: SignatureKind,
        signature: &[u8],
        certificate: &Self::Certificate,
        data: &[u8],
    ) -> bool;
}

/// Intermediate representation of the data Chrome uses from a cert.xml file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedRecoveryKeyStoreCertXml {
    /// The list of intermediate certificates as base64-encoded x509.
    pub intermediates: Vec<String>,
    /// The list of endpoint certificates as base64-encoded x509.
    pub endpoints: Vec<String>,
}

/// Intermediate representation of the data Chrome uses from a sig.xml file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedRecoveryKeyStoreSigXml {
    /// The list of intermediate certificates as base64-encoded x509.
    pub intermediates: Vec<String>,
    /// The leaf certificate as base64-encoded x509.
    pub certificate: String,
    /// The signature of the certificate over the cert.xml file.
    pub signature: String,
}

/// `ParseCertList`: reads the `<cert>` children of the current element.
/// Empty certificates are skipped.
fn parse_cert_list<R: XmlReader>(xml_reader: &mut R) -> Vec<String> {
    let mut cert_list = Vec::new();
    let starting_depth = xml_reader.depth();
    while xml_reader.read() && xml_reader.depth() > starting_depth {
        // Look for a <cert> element nested just under the starting tag.
        if !xml_reader.is_element()
            || xml_reader.depth() != starting_depth + 1
            || xml_reader.node_name() != "cert"
        {
            continue;
        }
        let mut cert = String::new();
        if !xml_reader.read_element_content(&mut cert) || cert.is_empty() {
            continue;
        }
        cert_list.push(cert);
    }
    cert_list
}

/// `ParseRecoveryKeyStoreCertXML`. Returns None if parsing failed.
pub fn parse_recovery_key_store_cert_xml<P: XmlParser>(
    parser: &P,
    cert_xml: &str,
) -> Option<ParsedRecoveryKeyStoreCertXml> {
    let mut xml_reader = parser.load(cert_xml);
    if !xml_reader.read() || xml_reader.node_name() != "certificate" {
        return None;
    }
    let mut intermediates = Vec::new();
    let mut endpoints = Vec::new();
    while xml_reader.read() {
        // Skip anything that is not an element nested under the root.
        if !xml_reader.is_element() || xml_reader.depth() != 1 {
            continue;
        }
        // We expect a single <intermediates> and <endpoints> tags. This code
        // only has the last tags take effect, but that should be okay.
        if xml_reader.node_name() == "intermediates" {
            intermediates = parse_cert_list(&mut xml_reader);
        } else if xml_reader.node_name() == "endpoints" {
            endpoints = parse_cert_list(&mut xml_reader);
        }
    }
    if intermediates.is_empty() || endpoints.is_empty() {
        return None;
    }
    Some(ParsedRecoveryKeyStoreCertXml {
        intermediates,
        endpoints,
    })
}

/// `ParseRecoveryKeyStoreSigXML`. Returns None if parsing failed.
pub fn parse_recovery_key_store_sig_xml<P: XmlParser>(
    parser: &P,
    sig_xml: &str,
) -> Option<ParsedRecoveryKeyStoreSigXml> {
    let mut xml_reader = parser.load(sig_xml);
    if !xml_reader.read() || xml_reader.node_name() != "signature" {
        return None;
    }
    let mut intermediates = Vec::new();
    let mut certificate = String::new();
    let mut signature = String::new();
    while xml_reader.read() {
        // Skip anything that is not an element nested under the root.
        if !xml_reader.is_element() || xml_reader.depth() != 1 {
            continue;
        }
        // We expect a single <intermediates>, <certificate>, and <value> tags.
        // This code only has the last tags take effect, but that should be
        // okay.
        if xml_reader.node_name() == "intermediates" {
            intermediates = parse_cert_list(&mut xml_reader);
        } else if xml_reader.node_name() == "certificate" {
            if !xml_reader.read_element_content(&mut certificate) {
                return None;
            }
        } else if xml_reader.node_name() == "value"
            && !xml_reader.read_element_content(&mut signature)
        {
            return None;
        }
    }
    if intermediates.is_empty() || certificate.is_empty() || signature.is_empty() {
        return None;
    }
    Some(ParsedRecoveryKeyStoreSigXml {
        intermediates,
        certificate,
        signature,
    })
}

/// `CertificateFromBase64`: decodes the base64 and parses the DER.
fn certificate_from_base64<P: CertificatePlatform>(
    platform: &P,
    b64: &str,
) -> Option<P::Certificate> {
    let certificate_data = base64_decode(b64)?;
    platform.parse_certificate(&certificate_data)
}

/// `ConstructTrustedCertStore`: a trust store with the root certificate of
/// the service as the only trust anchor. It runs at most once a day, so the
/// store is not kept.
///
/// # Panics
///
/// Panics if the root certificate does not parse, as the C++ `CHECK` does.
pub fn construct_trusted_cert_store<P: CertificatePlatform>(platform: &P) -> P::TrustStore {
    let mut trust_store = platform.new_trust_store();
    assert!(
        platform.add_trust_anchor(&mut trust_store, RECOVERABLE_KEY_STORE_SERVICE_ROOT_CA_CERT),
        "the recovery key store root certificate must parse"
    );
    trust_store
}

/// `VerifySignatureChain`: builds the chain of a base64-encoded certificate
/// with the given intermediates. Returns the leaf certificate if the chain is
/// valid, None otherwise. Intermediates with invalid base64 are skipped.
pub fn verify_signature_chain<P: CertificatePlatform>(
    platform: &P,
    certificate_b64: &str,
    intermediates_b64: &[String],
    current_time: Time,
) -> Option<P::Certificate> {
    let certificate = certificate_from_base64(platform, certificate_b64)?;
    let mut intermediates = Vec::new();
    for intermediate_b64 in intermediates_b64 {
        // Ignore invalid base64. We may still be able to build a valid path.
        if let Some(intermediate) = certificate_from_base64(platform, intermediate_b64) {
            intermediates.push(intermediate);
        }
    }
    let trust_store = construct_trusted_cert_store(platform);
    if !platform.build_path(&trust_store, &certificate, &intermediates, current_time) {
        return None;
    }
    Some(certificate)
}

/// `VerifySignature`: checks the signature by `certificate` over `cert_xml`.
pub fn verify_signature<P: CertificatePlatform>(
    platform: &P,
    certificate: &P::Certificate,
    cert_xml: &str,
    signature_b64: &str,
) -> bool {
    let Some(signature) = base64_decode(signature_b64) else {
        return false;
    };
    let kind = match platform.public_key_type(certificate) {
        PublicKeyType::Ecdsa => SignatureKind::EcdsaSha256,
        PublicKeyType::Rsa => SignatureKind::RsaPkcs1Sha256,
        PublicKeyType::Unknown => return false,
    };
    platform.verify_signature(kind, &signature, certificate, cert_xml.as_bytes())
}

/// `ExtractEndpointPublicKeys`: returns the public keys of the endpoints in
/// `cert_xml`. Endpoints whose chain is not valid are skipped, and so are
/// keys that are not ECDSA.
pub fn extract_endpoint_public_keys<P: CertificatePlatform, C: SecureBoxCrypto>(
    platform: &P,
    cert_xml: &ParsedRecoveryKeyStoreCertXml,
    current_time: Time,
) -> Vec<SecureBoxPublicKey<C>> {
    let mut result = Vec::new();
    for endpoint in &cert_xml.endpoints {
        let Some(certificate) =
            verify_signature_chain(platform, endpoint, &cert_xml.intermediates, current_time)
        else {
            continue;
        };
        // Only ECDSA public keys are supported.
        if platform.public_key_type(&certificate) != PublicKeyType::Ecdsa {
            continue;
        }
        // Extract the public key from the SPKI.
        let Some(ec_point_oct) =
            extract_subject_public_key_from_spki(platform.spki_tlv(&certificate))
        else {
            continue;
        };
        // ExtractSubjectPublicKeyFromSPKI does not remove the initial octet
        // encoding the number of unused bits in the ASN.1 BIT STRING so we do
        // it here. The public key is always byte-aligned. An empty value has
        // no first byte, so the endpoint is skipped.
        let Some(ec_point) = ec_point_oct.get(1..) else {
            continue;
        };
        let Some(key) = SecureBoxPublicKey::<C>::create_by_import(ec_point) else {
            continue;
        };
        result.push(key);
    }
    result
}

/// `trusted_vault::RecoveryKeyStoreCertificate`: a certificate chain from the
/// recovery key store.
#[derive(Debug)]
pub struct RecoveryKeyStoreCertificate<C: SecureBoxCrypto> {
    endpoint_public_keys: Vec<SecureBoxPublicKey<C>>,
}

impl<C: SecureBoxCrypto> RecoveryKeyStoreCertificate<C> {
    /// Parses a certificate from cert.xml and sig.xml. Returns None if parsing
    /// failed. This must only be called with values obtained from a trusted
    /// source, like https://gstatic.com. `xml_parser` reads both files.
    pub fn parse<P: CertificatePlatform, X: XmlParser>(
        platform: &P,
        xml_parser: &X,
        cert_xml: &str,
        sig_xml: &str,
        current_time: Time,
    ) -> Option<Self> {
        let parsed_sig_xml = parse_recovery_key_store_sig_xml(xml_parser, sig_xml)?;
        let signing_certificate = verify_signature_chain(
            platform,
            &parsed_sig_xml.certificate,
            &parsed_sig_xml.intermediates,
            current_time,
        )?;
        if !platform.has_digital_signature_key_usage(&signing_certificate) {
            return None;
        }
        if !verify_signature(
            platform,
            &signing_certificate,
            cert_xml,
            &parsed_sig_xml.signature,
        ) {
            return None;
        }
        let parsed_cert_xml = parse_recovery_key_store_cert_xml(xml_parser, cert_xml)?;
        let endpoint_public_keys =
            extract_endpoint_public_keys::<P, C>(platform, &parsed_cert_xml, current_time);
        if endpoint_public_keys.is_empty() {
            return None;
        }
        Some(Self {
            endpoint_public_keys,
        })
    }

    /// `endpoint_public_keys()`.
    pub fn endpoint_public_keys(&self) -> &[SecureBoxPublicKey<C>] {
        &self.endpoint_public_keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_certs::{
        CERT_XML, ENDPOINT1_PUBLIC_KEY, ENDPOINT2_PUBLIC_KEY, ENDPOINT3_PUBLIC_KEY, SIG_XML,
        VALID_CERTIFICATE_DATE_SECONDS,
    };
    use components_trusted_vault_s2::securebox::AeadAlgorithm;
    use net_cert_s2::asn1_util::{extract_spki_from_der_cert, Der};
    use std::cell::RefCell;

    /// A node of a document, as libxml's reader returns it.
    #[derive(Clone, Debug)]
    enum Node {
        /// An element start tag. `empty` is set for `<name/>`, which has no
        /// end node.
        Start {
            name: String,
            depth: i32,
            empty: bool,
        },
        /// An element end tag, at the depth of its start tag.
        End { name: String, depth: i32 },
        /// Character data, which is not an element.
        Text { text: String, depth: i32 },
    }

    /// A stand-in for libxml's `XmlReader`, for the well-formed documents of
    /// the tests. It handles elements, empty elements and text, and skips the
    /// XML declaration. It is not an XML parser.
    struct TestXmlReader {
        nodes: Vec<Node>,
        /// Index of the current node, or None before the first `read()`.
        current: Option<usize>,
    }

    impl TestXmlReader {
        fn parse(xml: &str) -> Self {
            let mut nodes = Vec::new();
            let mut open: Vec<String> = Vec::new();
            let mut rest = xml;
            while !rest.is_empty() {
                if let Some(after) = rest.strip_prefix("<?") {
                    // The XML declaration. It is not a node.
                    rest = after.split_once("?>").map_or("", |(_, r)| r);
                } else if let Some(after) = rest.strip_prefix("</") {
                    let (name, r) = after.split_once('>').unwrap_or((after, ""));
                    let name = name.trim().to_string();
                    open.pop();
                    nodes.push(Node::End {
                        name,
                        depth: open.len() as i32,
                    });
                    rest = r;
                } else if let Some(after) = rest.strip_prefix('<') {
                    let (tag, r) = after.split_once('>').unwrap_or((after, ""));
                    if let Some(name) = tag.strip_suffix('/') {
                        nodes.push(Node::Start {
                            name: name.trim().to_string(),
                            depth: open.len() as i32,
                            empty: true,
                        });
                    } else {
                        let name = tag.trim().to_string();
                        nodes.push(Node::Start {
                            name: name.clone(),
                            depth: open.len() as i32,
                            empty: false,
                        });
                        open.push(name);
                    }
                    rest = r;
                } else {
                    let end = rest.find('<').unwrap_or(rest.len());
                    let text = &rest[..end];
                    // Text outside the root element is not a node.
                    if !open.is_empty() {
                        nodes.push(Node::Text {
                            text: text.to_string(),
                            depth: open.len() as i32,
                        });
                    }
                    rest = &rest[end..];
                }
            }
            Self {
                nodes,
                current: None,
            }
        }
    }

    impl XmlReader for TestXmlReader {
        fn read(&mut self) -> bool {
            let next = self.current.map_or(0, |i| i + 1);
            if next < self.nodes.len() {
                self.current = Some(next);
                true
            } else {
                // Like libxml, the reader stays at the end once it is there.
                self.current = Some(self.nodes.len());
                false
            }
        }

        fn depth(&self) -> i32 {
            match self.current.and_then(|i| self.nodes.get(i)) {
                Some(Node::Start { depth, .. })
                | Some(Node::End { depth, .. })
                | Some(Node::Text { depth, .. }) => *depth,
                None => -1,
            }
        }

        fn is_element(&self) -> bool {
            matches!(
                self.current.and_then(|i| self.nodes.get(i)),
                Some(Node::Start { .. })
            )
        }

        fn node_name(&self) -> &str {
            match self.current.and_then(|i| self.nodes.get(i)) {
                Some(Node::Start { name, .. }) | Some(Node::End { name, .. }) => name,
                _ => "",
            }
        }

        fn read_element_content(&mut self, content: &mut String) -> bool {
            let Some(start) = self.current else {
                return false;
            };
            let (name, depth, empty) = match self.nodes.get(start) {
                Some(Node::Start { name, depth, empty }) => (name.clone(), *depth, *empty),
                _ => return false,
            };
            content.clear();
            if empty {
                return true;
            }
            let mut index = start + 1;
            while let Some(node) = self.nodes.get(index) {
                match node {
                    Node::Text { text, .. } => content.push_str(text),
                    Node::End {
                        name: end,
                        depth: d,
                    } if *end == name && *d == depth => {
                        self.current = Some(index);
                        return true;
                    }
                    // Child elements are not character content.
                    _ => return false,
                }
                index += 1;
            }
            false
        }
    }

    struct TestXmlParser;

    impl XmlParser for TestXmlParser {
        type Reader = TestXmlReader;
        fn load(&self, xml: &str) -> TestXmlReader {
            TestXmlReader::parse(xml)
        }
    }

    /// Positions of the test certificates in the test documents, as
    /// `recovery_key_store_certificate_test_util.cc` gives them.
    fn get_intermediate1() -> &'static str {
        &CERT_XML[354..2082]
    }
    fn get_intermediate2() -> &'static str {
        &CERT_XML[2100..3848]
    }
    fn get_endpoint1() -> &'static str {
        &CERT_XML[3899..5007]
    }
    fn get_endpoint2() -> &'static str {
        &CERT_XML[5025..6133]
    }
    fn get_endpoint3() -> &'static str {
        &CERT_XML[6151..7259]
    }
    fn get_certificate() -> &'static str {
        &SIG_XML[3615..5363]
    }
    fn get_signature() -> &'static str {
        &SIG_XML[5387..6071]
    }

    fn sorted(mut values: Vec<String>) -> Vec<String> {
        values.sort();
        values
    }

    #[test]
    fn internals_parse_valid_cert_xml() {
        let result = parse_recovery_key_store_cert_xml(&TestXmlParser, CERT_XML)
            .expect("the test cert.xml parses");
        assert_eq!(
            sorted(result.endpoints),
            sorted(vec![
                get_endpoint1().to_string(),
                get_endpoint2().to_string(),
                get_endpoint3().to_string(),
            ])
        );
        assert_eq!(
            sorted(result.intermediates),
            sorted(vec![
                get_intermediate1().to_string(),
                get_intermediate2().to_string(),
            ])
        );
    }

    #[test]
    fn internals_cert_xml_with_wrong_root_tag() {
        assert!(
            parse_recovery_key_store_cert_xml(&TestXmlParser, "<not-cert></not-cert>").is_none()
        );
    }

    #[test]
    fn internals_cert_xml_ignores_empty_certs() {
        let xml = "<certificate>\n  <intermediates>\n    <cert></cert>\n    <cert>intermediate</cert>\n  </intermediates>\n  <endpoints>\n    <cert>endpoint</cert>\n    <cert></cert>\n  </endpoints>\n</certificate>";
        let result = parse_recovery_key_store_cert_xml(&TestXmlParser, xml).expect("parses");
        assert_eq!(result.endpoints, vec!["endpoint"]);
        assert_eq!(result.intermediates, vec!["intermediate"]);
    }

    #[test]
    fn internals_cert_xml_ignores_unrecognized_tags() {
        let xml = "<certificate>\n  <something-else></something-else>\n  <another-thing/>\n  <intermediates>\n    <not-cert></not-cert>\n    <cert>intermediate</cert>\n    <also-not-cert/>\n  </intermediates>\n  <endpoints>\n    <not-cert></not-cert>\n    <cert>endpoint</cert>\n    <also-not-cert/>\n  </endpoints>\n  <something-else></something-else>\n  <another-thing/>\n</certificate>";
        let result = parse_recovery_key_store_cert_xml(&TestXmlParser, xml).expect("parses");
        assert_eq!(result.endpoints, vec!["endpoint"]);
        assert_eq!(result.intermediates, vec!["intermediate"]);
    }

    #[test]
    fn internals_cert_xml_ignores_nested_certs() {
        let xml = "<certificate>\n  <intermediates>\n    <should-ignore-this>\n      <cert>intermediate-should-be-ignored</cert>\n    </should-ignore-this>\n    <cert>intermediate</cert>\n    <also-not-cert/>\n  </intermediates>\n  <endpoints>\n    <should-ignore-this>\n      <cert>endpoint-should-be-ignored</cert>\n    </should-ignore-this>\n    <cert>endpoint</cert>\n  </endpoints>\n</certificate>";
        let result = parse_recovery_key_store_cert_xml(&TestXmlParser, xml).expect("parses");
        assert_eq!(result.endpoints, vec!["endpoint"]);
        assert_eq!(result.intermediates, vec!["intermediate"]);
    }

    #[test]
    fn internals_cert_xml_no_endpoints() {
        let xml = "<certificate>\n  <intermediates>\n    <cert>intermediate</cert>\n  </intermediates>\n</certificate>";
        assert!(parse_recovery_key_store_cert_xml(&TestXmlParser, xml).is_none());
    }

    #[test]
    fn internals_cert_xml_no_intermediates() {
        let xml = "<certificate>\n  <intermediates>\n  </intermediates>\n  <endpoints>\n    <cert>endpoint</cert>\n  </endpoints>\n</certificate>";
        assert!(parse_recovery_key_store_cert_xml(&TestXmlParser, xml).is_none());
    }

    #[test]
    fn internals_cert_xml_empty_string() {
        assert!(parse_recovery_key_store_cert_xml(&TestXmlParser, "").is_none());
    }

    #[test]
    fn internals_parse_valid_sig_xml() {
        let result = parse_recovery_key_store_sig_xml(&TestXmlParser, SIG_XML)
            .expect("the test sig.xml parses");
        assert_eq!(
            sorted(result.intermediates),
            sorted(vec![
                get_intermediate1().to_string(),
                get_intermediate2().to_string(),
            ])
        );
        assert_eq!(result.certificate, get_certificate());
        assert_eq!(result.signature, get_signature());
    }

    #[test]
    fn internals_sig_xml_with_wrong_root_tag() {
        assert!(parse_recovery_key_store_sig_xml(&TestXmlParser, "<not-sig></not-sig>").is_none());
    }

    #[test]
    fn internals_sig_xml_ignores_empty_certs() {
        let xml = "<signature>\n  <intermediates>\n    <cert></cert>\n    <cert>intermediate</cert>\n  </intermediates>\n  <certificate>certificate</certificate>\n  <value>signature</value>\n</signature>";
        let result = parse_recovery_key_store_sig_xml(&TestXmlParser, xml).expect("parses");
        assert_eq!(result.intermediates, vec!["intermediate"]);
        assert_eq!(result.certificate, "certificate");
        assert_eq!(result.signature, "signature");
    }

    #[test]
    fn internals_sig_xml_ignores_unrecognized_tags() {
        let xml = "<signature>\n  <intermediates>\n    <something-else></something-else>\n    <cert>intermediate</cert>\n    <something-else/>\n  </intermediates>\n  <unexpected></unexpected>\n  <certificate>certificate</certificate>\n  <value>signature</value>\n  <unexpected/>\n</signature>";
        let result = parse_recovery_key_store_sig_xml(&TestXmlParser, xml).expect("parses");
        assert_eq!(result.intermediates, vec!["intermediate"]);
        assert_eq!(result.certificate, "certificate");
        assert_eq!(result.signature, "signature");
    }

    #[test]
    fn internals_sig_xml_ignores_nested_certs() {
        let xml = "<signature>\n  <intermediates>\n    <nested>\n      <cert>should ignore this</cert>\n    </nested>\n    <cert>intermediate</cert>\n  </intermediates>\n  <unexpected></unexpected>\n  <certificate>certificate</certificate>\n  <value>signature</value>\n  <unexpected/>\n</signature>";
        let result = parse_recovery_key_store_sig_xml(&TestXmlParser, xml).expect("parses");
        assert_eq!(result.intermediates, vec!["intermediate"]);
        assert_eq!(result.certificate, "certificate");
        assert_eq!(result.signature, "signature");
    }

    #[test]
    fn internals_sig_xml_no_intermediates() {
        let xml = "<signature>\n  <certificate>certificate</certificate>\n  <value>signature</value>\n</signature>";
        assert!(parse_recovery_key_store_sig_xml(&TestXmlParser, xml).is_none());
    }

    #[test]
    fn internals_sig_xml_no_certificate() {
        let xml = "<signature>\n  <intermediates>\n    <cert>intermediate</cert>\n  </intermediates>\n  <value>signature</value>\n</signature>";
        assert!(parse_recovery_key_store_sig_xml(&TestXmlParser, xml).is_none());
    }

    #[test]
    fn internals_sig_xml_no_signature() {
        let xml = "<signature>\n  <intermediates>\n    <cert>intermediate</cert>\n  </intermediates>\n  <certificate>certificate</certificate>\n</signature>";
        assert!(parse_recovery_key_store_sig_xml(&TestXmlParser, xml).is_none());
    }

    #[test]
    fn internals_sig_xml_empty_string() {
        assert!(parse_recovery_key_store_sig_xml(&TestXmlParser, "").is_none());
    }

    /// A platform that accepts nothing. It is used only by the tests whose
    /// outcome is decided before any certificate is parsed.
    struct RejectingPlatform;

    impl CertificatePlatform for RejectingPlatform {
        type Certificate = ();
        type TrustStore = ();
        fn new_trust_store(&self) {}
        fn add_trust_anchor(&self, _trust_store: &mut (), _der: &[u8]) -> bool {
            false
        }
        fn parse_certificate(&self, _der: &[u8]) -> Option<()> {
            None
        }
        fn public_key_type(&self, _certificate: &()) -> PublicKeyType {
            PublicKeyType::Unknown
        }
        fn has_digital_signature_key_usage(&self, _certificate: &()) -> bool {
            false
        }
        fn spki_tlv<'a>(&self, _certificate: &'a ()) -> &'a [u8] {
            &[]
        }
        fn build_path(&self, _store: &(), _c: &(), _i: &[()], _t: Time) -> bool {
            false
        }
        fn verify_signature(&self, _k: SignatureKind, _s: &[u8], _c: &(), _d: &[u8]) -> bool {
            false
        }
    }

    #[test]
    fn internals_verify_signature_chain_certificate_not_b64() {
        let intermediates = vec![
            get_intermediate1().to_string(),
            get_intermediate2().to_string(),
        ];
        assert!(verify_signature_chain(
            &RejectingPlatform,
            "not base 64",
            &intermediates,
            Time::from_time_t(1_700_000_000),
        )
        .is_none());
    }

    /// Checks only the base64 step of `VerifySignature`. The C++ test
    /// `Internals_VerifySignatureNotBase64` also needs a valid chain first,
    /// which this platform cannot build, so it is not claimed as ported.
    #[test]
    fn verify_signature_rejects_not_base64_signature() {
        // The base64 check of the signature comes before any use of the
        // certificate, so a placeholder certificate is enough here.
        assert!(!verify_signature(
            &RejectingPlatform,
            &(),
            CERT_XML,
            "not base 64"
        ));
    }

    /// A platform that records what the crate passes to it and answers with
    /// fixed values. Its verdicts are not BoringSSL's. The tests that use it
    /// check only the inputs of the crate, which are the logic under test. The
    /// C++ tests whose result is a BoringSSL verdict are not ported with it.
    struct RecordingPlatform {
        /// The key type that `public_key_type` reports.
        key_type: PublicKeyType,
        /// The verdict of `build_path` and `verify_signature`.
        verdict: bool,
        /// The DER of each certificate that `parse_certificate` was given.
        parsed: RefCell<Vec<Vec<u8>>>,
        /// The intermediates and the time given to the last `build_path`.
        built: RefCell<Option<(Vec<Vec<u8>>, Time)>>,
        /// The kind, signature and data given to the last `verify_signature`.
        verified: RefCell<Option<VerifiedCall>>,
    }

    /// The arguments of one `verify_signature` call: kind, signature and data.
    type VerifiedCall = (SignatureKind, Vec<u8>, Vec<u8>);

    impl RecordingPlatform {
        fn new(key_type: PublicKeyType, verdict: bool) -> Self {
            Self {
                key_type,
                verdict,
                parsed: RefCell::new(Vec::new()),
                built: RefCell::new(None),
                verified: RefCell::new(None),
            }
        }
    }

    impl CertificatePlatform for RecordingPlatform {
        type Certificate = Vec<u8>;
        type TrustStore = ();
        fn new_trust_store(&self) {}
        fn add_trust_anchor(&self, _trust_store: &mut (), _der: &[u8]) -> bool {
            true
        }
        /// Accepts only DER that starts with a SEQUENCE tag, as a certificate
        /// does. Records each call.
        fn parse_certificate(&self, der: &[u8]) -> Option<Vec<u8>> {
            self.parsed.borrow_mut().push(der.to_vec());
            (der.first() == Some(&0x30)).then(|| der.to_vec())
        }
        fn public_key_type(&self, _certificate: &Vec<u8>) -> PublicKeyType {
            self.key_type
        }
        fn has_digital_signature_key_usage(&self, _certificate: &Vec<u8>) -> bool {
            true
        }
        fn spki_tlv<'a>(&self, _certificate: &'a Vec<u8>) -> &'a [u8] {
            &[]
        }
        fn build_path(
            &self,
            _store: &(),
            _certificate: &Vec<u8>,
            intermediates: &[Vec<u8>],
            current_time: Time,
        ) -> bool {
            *self.built.borrow_mut() = Some((intermediates.to_vec(), current_time));
            self.verdict
        }
        fn verify_signature(
            &self,
            kind: SignatureKind,
            signature: &[u8],
            _certificate: &Vec<u8>,
            data: &[u8],
        ) -> bool {
            *self.verified.borrow_mut() = Some((kind, signature.to_vec(), data.to_vec()));
            self.verdict
        }
    }

    /// The crate passes the intermediates that have valid base64, in order,
    /// after the leaf certificate. The C++ test
    /// `Internals_VerifySignatureChainSkipsNotB64Intermediates` checks the
    /// result of this, which is a BoringSSL verdict and is not ported.
    #[test]
    fn verify_signature_chain_passes_only_valid_intermediates() {
        let platform = RecordingPlatform::new(PublicKeyType::Rsa, true);
        let intermediates = vec![
            "not base 64".to_string(),
            get_intermediate1().to_string(),
            get_intermediate2().to_string(),
        ];
        let time = Time::from_time_t(1_700_000_000);
        let certificate =
            verify_signature_chain(&platform, get_certificate(), &intermediates, time);
        let leaf = base64_decode(get_certificate()).expect("the leaf is base64");
        let i1 = base64_decode(get_intermediate1()).expect("intermediate 1 is base64");
        let i2 = base64_decode(get_intermediate2()).expect("intermediate 2 is base64");
        assert_eq!(certificate, Some(leaf.clone()));
        assert_eq!(
            *platform.parsed.borrow(),
            vec![leaf, i1.clone(), i2.clone()],
            "the invalid base64 intermediate is never parsed"
        );
        assert_eq!(*platform.built.borrow(), Some((vec![i1, i2], time)));
    }

    /// The time that the caller gives reaches the path builder unchanged, both
    /// for a time after and a time before the validity period. The chain is
    /// rejected when the platform rejects it. The C++ tests
    /// `Internals_VerifySignatureChainExpired` and
    /// `Internals_VerifySignatureChainNotYetValid` check the verdict, which is
    /// BoringSSL's and is not ported.
    #[test]
    fn verify_signature_chain_passes_time_to_path_builder() {
        let platform = RecordingPlatform::new(PublicKeyType::Rsa, false);
        let intermediates = vec![get_intermediate1().to_string()];
        let after = Time::from_time_t(1_700_000_000 + 10_000 * 86_400);
        let before = Time::from_time_t(1_700_000_000 - 10_000 * 86_400);
        assert_eq!(
            verify_signature_chain(&platform, get_certificate(), &intermediates, after),
            None
        );
        assert_eq!(platform.built.borrow().as_ref().map(|b| b.1), Some(after));
        assert_eq!(
            verify_signature_chain(&platform, get_certificate(), &intermediates, before),
            None
        );
        assert_eq!(platform.built.borrow().as_ref().map(|b| b.1), Some(before));
    }

    /// The signature kind follows the key type, and the signed bytes are the
    /// cert.xml bytes and the decoded signature. An unknown key type is
    /// rejected before the platform is asked. The C++ tests
    /// `Internals_VerifySignature` and `Internals_VerifySignatureNotValid`
    /// check the verdict, which is BoringSSL's and is not ported.
    #[test]
    fn verify_signature_passes_kind_and_bytes_to_platform() {
        let signature = base64_decode(get_signature()).expect("the signature is base64");
        let certificate = vec![0x30];

        let rsa = RecordingPlatform::new(PublicKeyType::Rsa, true);
        assert!(verify_signature(
            &rsa,
            &certificate,
            CERT_XML,
            get_signature()
        ));
        assert_eq!(
            *rsa.verified.borrow(),
            Some((
                SignatureKind::RsaPkcs1Sha256,
                signature.clone(),
                CERT_XML.as_bytes().to_vec()
            ))
        );

        let ecdsa = RecordingPlatform::new(PublicKeyType::Ecdsa, true);
        assert!(verify_signature(
            &ecdsa,
            &certificate,
            CERT_XML,
            get_signature()
        ));
        assert_eq!(
            ecdsa.verified.borrow().as_ref().map(|v| v.0),
            Some(SignatureKind::EcdsaSha256)
        );

        let unknown = RecordingPlatform::new(PublicKeyType::Unknown, true);
        assert!(!verify_signature(
            &unknown,
            &certificate,
            CERT_XML,
            get_signature()
        ));
        assert_eq!(*unknown.verified.borrow(), None);
    }

    /// The SecureBox crypto of these tests. A public key is its X9.62
    /// uncompressed point, so the endpoint keys can be compared with the bytes
    /// of the C++ test. The point is checked for its length and its leading
    /// 0x04 only, not for being on the curve. The other functions are never
    /// reached by these tests, since no test makes a key.
    struct TestCrypto;

    impl SecureBoxCrypto for TestCrypto {
        type PrivateKey = ();
        type PublicKey = Vec<u8>;
        fn generate_ec_p256() {
            unreachable!("the test does not generate a key")
        }
        fn private_key_from_ec_p256_scalar(_scalar: &[u8]) -> Option<()> {
            unreachable!("the test does not import a private key")
        }
        fn private_key_is_ec_p256(_key: &()) -> bool {
            unreachable!("the test does not use a private key")
        }
        fn private_key_to_ec_p256_scalar(_key: &()) -> [u8; 32] {
            unreachable!("the test does not use a private key")
        }
        fn public_key_from_private_key(_key: &()) -> Vec<u8> {
            unreachable!("the test does not use a private key")
        }
        fn public_key_from_ec_p256_point(point: &[u8]) -> Option<Vec<u8>> {
            (point.len() == 65 && point.first() == Some(&0x04)).then(|| point.to_vec())
        }
        fn public_key_is_ec_p256(key: &Vec<u8>) -> bool {
            key.len() == 65 && key.first() == Some(&0x04)
        }
        fn public_key_to_uncompressed_x962_point(key: &Vec<u8>) -> Vec<u8> {
            key.clone()
        }
        fn ecdh_p256(_public_key: &Vec<u8>, _private_key: &()) -> [u8; 32] {
            unreachable!("the test does not run a key agreement")
        }
        fn hkdf_sha256_aes128_key(_key_material: &[u8], _salt: &[u8], _info: &[u8]) -> [u8; 16] {
            unreachable!("the test does not derive a key")
        }
        fn random_bytes(_length: usize) -> Vec<u8> {
            unreachable!("the test does not draw random bytes")
        }
        fn aead_seal(
            _algorithm: AeadAlgorithm,
            _key: &[u8],
            _plaintext: &[u8],
            _nonce: &[u8],
            _additional_data: &[u8],
        ) -> Vec<u8> {
            unreachable!("the test does not seal")
        }
        fn aead_open(
            _algorithm: AeadAlgorithm,
            _key: &[u8],
            _ciphertext: &[u8],
            _nonce: &[u8],
            _additional_data: &[u8],
        ) -> Option<Vec<u8>> {
            unreachable!("the test does not open")
        }
        fn hmac_sha256(_key: &[u8], _data: &[u8]) -> [u8; 32] {
            unreachable!("the test does not use HMAC")
        }
        fn hmac_sha256_verify(_key: &[u8], _data: &[u8], _mac: &[u8; 32]) -> bool {
            unreachable!("the test does not use HMAC")
        }
    }

    /// C++ `Parse_BadSigXml`. The sig.xml fails to parse, so no certificate is
    /// parsed and the platform is never asked.
    #[test]
    fn parse_bad_sig_xml() {
        let platform = RecordingPlatform::new(PublicKeyType::Rsa, true);
        assert!(RecoveryKeyStoreCertificate::<TestCrypto>::parse(
            &platform,
            &TestXmlParser,
            CERT_XML,
            "not sig xml",
            Time::from_time_t(1_700_000_000),
        )
        .is_none());
        assert!(platform.parsed.borrow().is_empty());
        assert!(platform.built.borrow().is_none());
    }

    /// C++ `Parse_BadChain`. The chain of a sig.xml with one intermediate and
    /// a leaf that is not valid base64 is not built, so the path builder is
    /// never called.
    #[test]
    fn parse_bad_chain() {
        let bad_sig_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<signature>\n  <intermediates>\n    <cert>intermediate</cert>\n  </intermediates>\n  <certificate>certificate</certificate>\n  <value>signature</value>\n</signature>";
        let platform = RecordingPlatform::new(PublicKeyType::Rsa, true);
        assert!(RecoveryKeyStoreCertificate::<TestCrypto>::parse(
            &platform,
            &TestXmlParser,
            CERT_XML,
            bad_sig_xml,
            Time::from_time_t(1_700_000_000),
        )
        .is_none());
        assert!(platform.built.borrow().is_none());
    }

    /// A certificate of the fixed test data as the platform keeps it: its DER
    /// and the DER of its SubjectPublicKeyInfo.
    #[derive(Clone, Debug, PartialEq)]
    struct TestCertificate {
        der: Vec<u8>,
        spki: Vec<u8>,
    }

    /// `ecPublicKey` (1.2.840.10045.2.1) without its tag.
    const OID_EC_PUBLIC_KEY: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
    /// `rsaEncryption` (1.2.840.113549.1.1.1) without its tag.
    const OID_RSA_ENCRYPTION: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
    /// The `notBefore` of the signing certificate of the test data,
    /// 2023-09-05 21:51:00 UTC. The endpoints start two seconds earlier, at
    /// 21:50:58 UTC, which this stand-in does not model.
    const TEST_CHAIN_NOT_BEFORE: i64 = 1_693_950_660;
    /// The `notAfter` of the endpoint certificates, 2025-04-09 00:00:00 UTC.
    const TEST_CHAIN_NOT_AFTER: i64 = 1_744_156_800;

    /// The DER of the certificates of the test data: the signing certificate,
    /// its two intermediates and the three endpoints.
    fn test_chain_ders() -> Vec<Vec<u8>> {
        [
            get_certificate(),
            get_intermediate1(),
            get_intermediate2(),
            get_endpoint1(),
            get_endpoint2(),
            get_endpoint3(),
        ]
        .iter()
        .map(|b64| base64_decode(b64).expect("the test certificate is base64"))
        .collect()
    }

    /// The OID of the key algorithm of a SubjectPublicKeyInfo, without its tag.
    fn spki_algorithm_oid(spki: &[u8]) -> Option<&[u8]> {
        let mut parser = Der::new(spki);
        let mut spki_parser = parser.read_sequence()?;
        let mut algorithm = spki_parser.read_sequence()?;
        // The tag of an OBJECT IDENTIFIER.
        algorithm.read_tag(0x06)
    }

    /// The `CertificatePlatform` of the fixed test data. It answers as
    /// BoringSSL does for the certificates of the C++ test: the chain of the
    /// test data is valid from `TEST_CHAIN_NOT_BEFORE` to `TEST_CHAIN_NOT_AFTER`,
    /// the key types and the SubjectPublicKeyInfo are read from the DER, and
    /// the signature of the signing certificate is valid for `kCertXml` only.
    /// Other certificates and data are rejected.
    struct FixedPlatform;

    impl CertificatePlatform for FixedPlatform {
        type Certificate = TestCertificate;
        type TrustStore = ();

        fn new_trust_store(&self) {}

        /// Only the recovery key store root certificate parses as a trust anchor.
        fn add_trust_anchor(&self, _trust_store: &mut (), der: &[u8]) -> bool {
            der == crate::root_ca::RECOVERABLE_KEY_STORE_SERVICE_ROOT_CA_CERT
        }

        fn parse_certificate(&self, der: &[u8]) -> Option<TestCertificate> {
            let spki = extract_spki_from_der_cert(der)?.to_vec();
            Some(TestCertificate {
                der: der.to_vec(),
                spki,
            })
        }

        fn public_key_type(&self, certificate: &TestCertificate) -> PublicKeyType {
            match spki_algorithm_oid(&certificate.spki) {
                Some(OID_EC_PUBLIC_KEY) => PublicKeyType::Ecdsa,
                Some(OID_RSA_ENCRYPTION) => PublicKeyType::Rsa,
                _ => PublicKeyType::Unknown,
            }
        }

        /// The signing certificate of the test data has the digital signature
        /// key usage, and it is the only certificate that is asked.
        fn has_digital_signature_key_usage(&self, _certificate: &TestCertificate) -> bool {
            true
        }

        fn spki_tlv<'a>(&self, certificate: &'a TestCertificate) -> &'a [u8] {
            &certificate.spki
        }

        fn build_path(
            &self,
            _trust_store: &(),
            certificate: &TestCertificate,
            intermediates: &[TestCertificate],
            current_time: Time,
        ) -> bool {
            let seconds = current_time.to_time_t();
            let in_validity = (TEST_CHAIN_NOT_BEFORE..=TEST_CHAIN_NOT_AFTER).contains(&seconds);
            let chain_ders = test_chain_ders();
            let known = |der: &[u8]| chain_ders.iter().any(|d| d == der);
            in_validity && known(&certificate.der) && intermediates.iter().all(|i| known(&i.der))
        }

        /// Valid only for the signature of the signing certificate over
        /// `kCertXml`, with RSA PKCS#1 SHA-256.
        fn verify_signature(
            &self,
            kind: SignatureKind,
            signature: &[u8],
            certificate: &TestCertificate,
            data: &[u8],
        ) -> bool {
            let signer = base64_decode(get_certificate()).expect("the signer is base64");
            let valid_signature = base64_decode(get_signature()).expect("the signature is base64");
            kind == SignatureKind::RsaPkcs1Sha256
                && certificate.der == signer
                && signature == valid_signature.as_slice()
                && data == CERT_XML.as_bytes()
        }
    }

    /// The date of `kValidCertificateDate` of the C++ test.
    fn valid_certificate_date() -> Time {
        Time::from_time_t(VALID_CERTIFICATE_DATE_SECONDS)
    }

    /// The endpoint public keys of the C++ test, in the order of `kCertXml`.
    fn expected_endpoint_keys() -> [Vec<u8>; 3] {
        [
            ENDPOINT1_PUBLIC_KEY.to_vec(),
            ENDPOINT2_PUBLIC_KEY.to_vec(),
            ENDPOINT3_PUBLIC_KEY.to_vec(),
        ]
    }

    #[test]
    fn internals_extract_endpoint_pks() {
        let cert_xml = parse_recovery_key_store_cert_xml(&TestXmlParser, CERT_XML).expect("parses");
        let keys: Vec<SecureBoxPublicKey<TestCrypto>> =
            extract_endpoint_public_keys(&FixedPlatform, &cert_xml, valid_certificate_date());
        assert_eq!(keys.len(), 3);
        for (key, expected) in keys.iter().zip(expected_endpoint_keys()) {
            assert_eq!(key.export_to_bytes(), expected);
        }
    }

    #[test]
    fn internals_extract_endpoint_ignores_bad_certs() {
        let mut cert_xml =
            parse_recovery_key_store_cert_xml(&TestXmlParser, CERT_XML).expect("parses");
        cert_xml.endpoints.push("aabbcc".to_string());
        let keys: Vec<SecureBoxPublicKey<TestCrypto>> =
            extract_endpoint_public_keys(&FixedPlatform, &cert_xml, valid_certificate_date());
        assert_eq!(keys.len(), 3);
    }

    #[test]
    fn internals_extract_endpoint_ignores_bad_base64() {
        let mut cert_xml =
            parse_recovery_key_store_cert_xml(&TestXmlParser, CERT_XML).expect("parses");
        cert_xml.endpoints.push("not base 64".to_string());
        let keys: Vec<SecureBoxPublicKey<TestCrypto>> =
            extract_endpoint_public_keys(&FixedPlatform, &cert_xml, valid_certificate_date());
        assert_eq!(keys.len(), 3);
    }

    #[test]
    fn parse_success() {
        let certificate = RecoveryKeyStoreCertificate::<TestCrypto>::parse(
            &FixedPlatform,
            &TestXmlParser,
            CERT_XML,
            SIG_XML,
            valid_certificate_date(),
        )
        .expect("the test documents parse");
        let keys = certificate.endpoint_public_keys();
        assert_eq!(keys.len(), 3);
        for (key, expected) in keys.iter().zip(expected_endpoint_keys()) {
            assert_eq!(key.export_to_bytes(), expected);
        }
    }

    #[test]
    fn parse_bad_cert_xml() {
        // The signature is over kCertXml, so it does not verify this document.
        assert!(RecoveryKeyStoreCertificate::<TestCrypto>::parse(
            &FixedPlatform,
            &TestXmlParser,
            "not cert xml",
            SIG_XML,
            valid_certificate_date(),
        )
        .is_none());
    }

    #[test]
    fn parse_bad_signature() {
        let signature_start = SIG_XML
            .find(get_signature())
            .expect("the signature is in sig.xml");
        let mut sig_xml = SIG_XML.to_string();
        sig_xml.replace_range(signature_start..signature_start + 1, "X");
        assert!(RecoveryKeyStoreCertificate::<TestCrypto>::parse(
            &FixedPlatform,
            &TestXmlParser,
            CERT_XML,
            &sig_xml,
            valid_certificate_date(),
        )
        .is_none());
    }

    /// The intermediates of the test data, in the order of `kCertXml`.
    fn test_intermediates() -> Vec<String> {
        vec![
            get_intermediate1().to_string(),
            get_intermediate2().to_string(),
        ]
    }

    /// C++ `Internals_VerifySignatureChainSuccess`.
    #[test]
    fn internals_verify_signature_chain_success() {
        assert!(verify_signature_chain(
            &FixedPlatform,
            get_certificate(),
            &test_intermediates(),
            valid_certificate_date(),
        )
        .is_some());
    }

    /// C++ `Internals_VerifySignatureChainSkipsNotB64Intermediates`.
    #[test]
    fn internals_verify_signature_chain_skips_not_b64_intermediates() {
        let mut intermediates = vec!["not base 64".to_string()];
        intermediates.extend(test_intermediates());
        assert!(verify_signature_chain(
            &FixedPlatform,
            get_certificate(),
            &intermediates,
            valid_certificate_date(),
        )
        .is_some());
    }

    /// C++ `Internals_VerifySignatureChainExpired`: 10000 days after the
    /// validity period of the chain.
    #[test]
    fn internals_verify_signature_chain_expired() {
        let date = Time::from_time_t(VALID_CERTIFICATE_DATE_SECONDS + 10_000 * 86_400);
        assert!(verify_signature_chain(
            &FixedPlatform,
            get_certificate(),
            &test_intermediates(),
            date,
        )
        .is_none());
    }

    /// C++ `Internals_VerifySignatureChainNotYetValid`: 10000 days before the
    /// validity period of the chain.
    #[test]
    fn internals_verify_signature_chain_not_yet_valid() {
        let date = Time::from_time_t(VALID_CERTIFICATE_DATE_SECONDS - 10_000 * 86_400);
        assert!(verify_signature_chain(
            &FixedPlatform,
            get_certificate(),
            &test_intermediates(),
            date,
        )
        .is_none());
    }

    /// C++ `Internals_VerifySignature`.
    #[test]
    fn internals_verify_signature() {
        let certificate = verify_signature_chain(
            &FixedPlatform,
            get_certificate(),
            &test_intermediates(),
            valid_certificate_date(),
        )
        .expect("the test chain is valid");
        assert!(verify_signature(
            &FixedPlatform,
            &certificate,
            CERT_XML,
            get_signature(),
        ));
    }

    /// C++ `Internals_VerifySignatureNotValid`: the first character of the
    /// signature is changed to 'X'.
    #[test]
    fn internals_verify_signature_not_valid() {
        let certificate = verify_signature_chain(
            &FixedPlatform,
            get_certificate(),
            &test_intermediates(),
            valid_certificate_date(),
        )
        .expect("the test chain is valid");
        let mut invalid_signature = get_signature().to_string();
        invalid_signature.replace_range(0..1, "X");
        assert!(!verify_signature(
            &FixedPlatform,
            &certificate,
            CERT_XML,
            &invalid_signature,
        ));
    }

    /// C++ `Internals_VerifySignatureNotBase64`.
    #[test]
    fn internals_verify_signature_not_base64() {
        let certificate = verify_signature_chain(
            &FixedPlatform,
            get_certificate(),
            &test_intermediates(),
            valid_certificate_date(),
        )
        .expect("the test chain is valid");
        assert!(!verify_signature(
            &FixedPlatform,
            &certificate,
            CERT_XML,
            "not base 64",
        ));
    }
}
