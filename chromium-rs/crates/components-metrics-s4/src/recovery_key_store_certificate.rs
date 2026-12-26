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
    use crate::test_certs::{CERT_XML, SIG_XML};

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
}
