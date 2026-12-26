// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/internal/cert_issuer_source_aia.h` and
//! `net/cert/internal/cert_issuer_source_aia.cc`.
//!
//! [`CertIssuerSourceAia`] fetches the issuers of a certificate from the URLs
//! in its AuthorityInfoAccess extension, using a [`CertNetFetcher`].
//!
//! The BoringSSL types that the C++ class uses are traits here, because they
//! are not in this slice: [`CertIssuerSource`] is `bssl::CertIssuerSource`,
//! [`ParsedCertificate`] is `bssl::ParsedCertificate`, [`CertificateParser`]
//! is `bssl::ParsedCertificate::Create`, and [`PemTokenizer`] is
//! `bssl::PEMTokenizer` with the header `CERTIFICATE`.

use std::rc::Rc;
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use net_base_s2::net_error_list::{Error, OK};
use net_cert_s2::cert_net_fetcher::{CertNetFetcher, CertNetFetcherRequest};
use net_cert_s3::x509_util::{
    create_cert_buffers_from_pkcs7_bytes, create_parsed_certificate, ParseCertificateOptions,
    ParsedCertificateView, Pkcs7Parser,
};
use net_ssl_s1::x509_certificate::CryptoBuffer;
use url_s2::gurl::GURL;

/// The timeout of each fetch, in milliseconds.
const TIMEOUT_MILLISECONDS: i32 = 10000;
/// The largest response that is read.
const MAX_RESPONSE_BYTES: i32 = 65536;
/// The number of URLs that are fetched for one certificate.
const MAX_FETCHES_PER_CERT: usize = 5;

/// `bssl::ParsedCertificate`, the parts that this class reads.
pub trait ParsedCertificate: ParsedCertificateView {
    /// Returns true if the certificate has an AuthorityInfoAccess extension.
    fn has_authority_info_access(&self) -> bool;
    /// The `id-ad-caIssuers` URIs of the AuthorityInfoAccess extension, as
    /// bytes. The C++ URIs are `std::string`, so they may hold any bytes.
    fn ca_issuers_uris(&self) -> &[Vec<u8>];
    /// The DER encoding of the certificate.
    fn der_cert(&self) -> &[u8];
}

/// `bssl::ParsedCertificate::Create`, which makes a certificate from its
/// buffer. It returns `None` when the certificate does not parse.
pub trait CertificateParser {
    type Cert: ParsedCertificate;

    fn create(
        &self,
        cert_buffer: Arc<dyn CryptoBuffer>,
        options: ParseCertificateOptions,
    ) -> Option<Self::Cert>;
}

/// `bssl::PEMTokenizer` with the single header `CERTIFICATE`. It returns the
/// DER bytes of the first such block, or `None` when there is none.
pub trait PemTokenizer {
    fn first_certificate_der(&self, text: &[u8]) -> Option<Vec<u8>>;
}

/// `bssl::CertIssuerSource::Request`.
pub trait CertIssuerSourceRequest<P> {
    /// Adds the next issuers that are found to `issuers`, `GetNext`. Returns
    /// when one fetch has added certificates, or when there are no more fetches.
    fn get_next(&mut self, issuers: &mut Vec<Arc<P>>);
}

/// `bssl::CertIssuerSource`.
pub trait CertIssuerSource<P> {
    /// `SyncGetIssuersOf`. Its result is always empty for the AIA source.
    fn sync_get_issuers_of(&self, cert: &P, issuers: &mut Vec<Arc<P>>);

    /// `AsyncGetIssuersOf`. It returns `None` when there is nothing to fetch.
    fn async_get_issuers_of(&self, cert: &P) -> Option<Box<dyn CertIssuerSourceRequest<P>>>;
}

/// The parsing helpers of the AIA source. They are shared by the source and by
/// its requests.
pub struct AiaParsing<C: CertificateParser> {
    /// `ParsedCertificate::Create`.
    pub parser: C,
    /// `x509_util::CreateCertBuffersFromPKCS7Bytes`.
    pub pkcs7: Box<dyn Pkcs7Parser>,
    /// `bssl::PEMTokenizer`.
    pub pem: Box<dyn PemTokenizer>,
    /// The features that the certificate parser reads.
    pub features: FeatureList,
    /// The histograms that the certificate parser records.
    pub histograms: Histograms,
}

/// The `CRYPTO_BUFFER` of the fetched bytes.
#[derive(Debug)]
struct DerBuffer(Vec<u8>);

impl CryptoBuffer for DerBuffer {
    fn bytes(&self) -> &[u8] {
        &self.0
    }
}

/// `x509_util::CreateCryptoBuffer`.
fn create_crypto_buffer(data: &[u8]) -> Arc<dyn CryptoBuffer> {
    Arc::new(DerBuffer(data.to_vec()))
}

/// `ParseCertFromDer`. It appends the certificate to `results` and returns
/// true, or returns false.
fn parse_cert_from_der<C: CertificateParser>(
    parsing: &AiaParsing<C>,
    data: &[u8],
    results: &mut Vec<Arc<C::Cert>>,
) -> bool {
    let options = net_cert_s3::x509_util::default_parse_certificate_options(&parsing.features);
    let cert = create_parsed_certificate(
        create_crypto_buffer(data),
        |buffer, _| parsing.parser.create(buffer, options),
        &parsing.features,
        &parsing.histograms,
    );
    match cert {
        Some(cert) => {
            // The C++ logs the parsing error, `errors.ToDebugString()`, and this
            // port does not log it.
            results.push(Arc::new(cert));
            true
        }
        None => false,
    }
}

/// `ParseCertsFromCms`. A certs-only CMS message is a PKCS#7 SignedData
/// structure without signed content, RFC 3851 section 3.2.2 and RFC 2315
/// section 9.1. The C++ comment notes that this also accepts SignedData with
/// CRLs or content, and ignores them.
fn parse_certs_from_cms<C: CertificateParser>(
    parsing: &AiaParsing<C>,
    data: &[u8],
    results: &mut Vec<Arc<C::Cert>>,
) -> bool {
    let mut cert_buffers = Vec::new();
    if !create_cert_buffers_from_pkcs7_bytes(data, parsing.pkcs7.as_ref(), &mut cert_buffers) {
        return false;
    }

    let options = net_cert_s3::x509_util::default_parse_certificate_options(&parsing.features);
    let mut any_succeeded = false;
    for cert_buffer in cert_buffers {
        let cert = create_parsed_certificate(
            cert_buffer,
            |buffer, _| parsing.parser.create(buffer, options),
            &parsing.features,
            &parsing.histograms,
        );
        match cert {
            Some(cert) => {
                results.push(Arc::new(cert));
                any_succeeded = true;
            }
            None => continue,
        }
    }
    any_succeeded
}

/// `ParseCertFromPem`. It parses the first `CERTIFICATE` block as DER.
fn parse_cert_from_pem<C: CertificateParser>(
    parsing: &AiaParsing<C>,
    data: &[u8],
    results: &mut Vec<Arc<C::Cert>>,
) -> bool {
    match parsing.pem.first_certificate_der(data) {
        Some(der) => parse_cert_from_der(parsing, &der, results),
        None => false,
    }
}

/// `AiaRequest`. It holds one fetch for each URL, and gives the results in the
/// order of the URLs.
struct AiaRequest<C: CertificateParser> {
    parsing: Rc<AiaParsing<C>>,
    /// The fetches. A fetch is taken out when it is waited for, as C++ moves it
    /// out of the vector, so it is dropped at the end of its turn.
    cert_fetcher_requests: Vec<Option<Box<dyn CertNetFetcherRequest>>>,
    current_request: usize,
}

impl<C: CertificateParser> AiaRequest<C> {
    fn new(parsing: Rc<AiaParsing<C>>) -> Self {
        Self {
            parsing,
            cert_fetcher_requests: Vec::new(),
            current_request: 0,
        }
    }

    fn add_cert_fetcher_request(&mut self, cert_fetcher_request: Box<dyn CertNetFetcherRequest>) {
        self.cert_fetcher_requests.push(Some(cert_fetcher_request));
    }

    /// `AddCompletedFetchToResults`. It returns true if certificates were added
    /// to `results`.
    fn add_completed_fetch_to_results(
        &self,
        error: Error,
        fetched_bytes: &[u8],
        results: &mut Vec<Arc<C::Cert>>,
    ) -> bool {
        if error != OK {
            // The C++ logs the error here, `AiaRequest::OnFetchCompleted got
            // error`, and this port does not log it.
            return false;
        }
        // RFC 5280 section 4.2.2.1: certificates may be served as individual
        // DER certificates, and SHOULD be accepted as certs-only CMS messages.
        // Some AIA responses are PEM, which is not in the RFC 5280 profile.
        parse_cert_from_der(&self.parsing, fetched_bytes, results)
            || parse_certs_from_cms(&self.parsing, fetched_bytes, results)
            || parse_cert_from_pem(&self.parsing, fetched_bytes, results)
    }
}

impl<C: CertificateParser> CertIssuerSourceRequest<C::Cert> for AiaRequest<C> {
    fn get_next(&mut self, out_certs: &mut Vec<Arc<C::Cert>>) {
        // The C++ comment says that the first request to complete should be taken,
        // rather than the first in order. This waits in the order of the URLs.
        while self.current_request < self.cert_fetcher_requests.len() {
            let index = self.current_request;
            self.current_request += 1;
            let Some(mut req) = self
                .cert_fetcher_requests
                .get_mut(index)
                .and_then(Option::take)
            else {
                break;
            };
            let (error, bytes) = req.wait_for_result();
            if self.add_completed_fetch_to_results(error, &bytes, out_certs) {
                return;
            }
        }
    }
}

/// `net::CertIssuerSourceAia`.
pub struct CertIssuerSourceAia<C: CertificateParser> {
    cert_fetcher: Rc<dyn CertNetFetcher>,
    parsing: Rc<AiaParsing<C>>,
}

impl<C: CertificateParser> CertIssuerSourceAia<C> {
    /// Creates the source. It must be used on the thread that `cert_fetcher`
    /// runs on.
    pub fn new(cert_fetcher: Rc<dyn CertNetFetcher>, parsing: AiaParsing<C>) -> Self {
        Self {
            cert_fetcher,
            parsing: Rc::new(parsing),
        }
    }
}

impl<C> CertIssuerSource<C::Cert> for CertIssuerSourceAia<C>
where
    C: CertificateParser + 'static,
{
    fn sync_get_issuers_of(&self, _cert: &C::Cert, _issuers: &mut Vec<Arc<C::Cert>>) {
        // CertIssuerSourceAia never returns synchronous results.
    }

    fn async_get_issuers_of(
        &self,
        cert: &C::Cert,
    ) -> Option<Box<dyn CertIssuerSourceRequest<C::Cert>>> {
        if !cert.has_authority_info_access() {
            return None;
        }

        // RFC 5280 section 4.2.2.1: an AuthorityInfoAccess extension may list
        // several id-ad-caIssuers URIs, which may name different locations.
        // `GURL(uri)` takes the bytes of the URI, which need not be UTF-8.
        let deps = url_parse_s1::Url::default();
        let mut urls: Vec<GURL> = Vec::new();
        for uri in cert.ca_issuers_uris() {
            let url = GURL::from_bytes(&deps, uri);
            if !url.is_valid() {
                // `invalid AIA URL`. The C++ logs it, and this port does not.
                continue;
            }
            if urls.len() < MAX_FETCHES_PER_CERT {
                urls.push(url);
            }
            // Otherwise it is `kMaxFetchesPerCert exceeded`. The C++ comment says
            // the limit should count only the supported schemes, not all URLs.
            // That is not logged here.
        }

        if urls.is_empty() {
            return None;
        }

        let mut aia_request = AiaRequest::new(Rc::clone(&self.parsing));
        for url in &urls {
            aia_request.add_cert_fetcher_request(self.cert_fetcher.fetch_ca_issuers(
                url,
                TIMEOUT_MILLISECONDS,
                MAX_RESPONSE_BYTES,
            ));
        }
        Some(Box::new(aia_request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::RefCell;

    use net_base_s2::net_error_list::ERR_FAILED;
    use net_cert_s3::x509_util::ParsedCertificateView;

    /// A parsed certificate that holds only its AIA URIs.
    #[derive(Debug)]
    struct FakeCert {
        uris: Vec<Vec<u8>>,
    }

    impl ParsedCertificateView for FakeCert {
        fn serial_number(&self) -> &[u8] {
            &[]
        }
        fn subject_tlv(&self) -> &[u8] {
            &[]
        }
        fn issuer_tlv(&self) -> &[u8] {
            &[]
        }
    }

    impl ParsedCertificate for FakeCert {
        fn has_authority_info_access(&self) -> bool {
            !self.uris.is_empty()
        }
        fn ca_issuers_uris(&self) -> &[Vec<u8>] {
            &self.uris
        }
        fn der_cert(&self) -> &[u8] {
            &[]
        }
    }

    /// The certificate parser is never reached, because the fetches fail.
    struct NoParser;

    impl CertificateParser for NoParser {
        type Cert = FakeCert;

        fn create(
            &self,
            _cert_buffer: Arc<dyn CryptoBuffer>,
            _options: ParseCertificateOptions,
        ) -> Option<FakeCert> {
            None
        }
    }

    struct NoPkcs7;

    impl Pkcs7Parser for NoPkcs7 {
        fn raw_certificates(&self, _data: &[u8]) -> Option<Vec<Arc<dyn CryptoBuffer>>> {
            None
        }
    }

    struct NoPem;

    impl PemTokenizer for NoPem {
        fn first_certificate_der(&self, _text: &[u8]) -> Option<Vec<u8>> {
            None
        }
    }

    /// A request whose fetch fails, so it returns no bytes.
    struct FailedRequest;

    impl CertNetFetcherRequest for FailedRequest {
        fn wait_for_result(&mut self) -> (Error, Vec<u8>) {
            (ERR_FAILED, Vec::new())
        }
    }

    /// A fetcher that records the URL of each CA issuers fetch, as its
    /// canonical spec.
    #[derive(Default)]
    struct RecordingFetcher {
        fetched: RefCell<Vec<String>>,
    }

    impl CertNetFetcher for RecordingFetcher {
        fn shutdown(&self) {}

        fn fetch_ca_issuers(
            &self,
            url: &GURL,
            _timeout_milliseconds: i32,
            _max_response_bytes: i32,
        ) -> Box<dyn CertNetFetcherRequest> {
            self.fetched
                .borrow_mut()
                .push(String::from_utf8_lossy(url.spec()).into_owned());
            Box::new(FailedRequest)
        }

        fn fetch_crl(
            &self,
            _url: &GURL,
            _timeout_milliseconds: i32,
            _max_response_bytes: i32,
        ) -> Box<dyn CertNetFetcherRequest> {
            Box::new(FailedRequest)
        }

        fn fetch_ocsp(
            &self,
            _url: &GURL,
            _timeout_milliseconds: i32,
            _max_response_bytes: i32,
        ) -> Box<dyn CertNetFetcherRequest> {
            Box::new(FailedRequest)
        }
    }

    fn source_for(fetcher: Rc<RecordingFetcher>) -> CertIssuerSourceAia<NoParser> {
        CertIssuerSourceAia::new(
            fetcher,
            AiaParsing {
                parser: NoParser,
                pkcs7: Box::new(NoPkcs7),
                pem: Box::new(NoPem),
                features: FeatureList::default(),
                histograms: Histograms::default(),
            },
        )
    }

    // The AIA URI is bytes, which need not be UTF-8. A byte that is not ASCII
    // in the path is percent-encoded by the URL parser, as `GURL(std::string)`
    // does, and the URL is fetched.
    #[test]
    fn non_utf8_aia_path_is_percent_encoded_and_fetched() {
        let fetcher = Rc::new(RecordingFetcher::default());
        let source = source_for(Rc::clone(&fetcher));
        let cert = FakeCert {
            uris: vec![
                b"http://ca.example.test/\xffa".to_vec(),
                b"http://ca.example.test/b".to_vec(),
            ],
        };

        let request = source.async_get_issuers_of(&cert);

        assert!(request.is_some());
        assert_eq!(
            *fetcher.fetched.borrow(),
            vec![
                "http://ca.example.test/%FFa".to_owned(),
                "http://ca.example.test/b".to_owned(),
            ]
        );
    }

    // A URI whose host is not valid UTF-8 is not a valid URL, so it is skipped
    // and nothing is fetched.
    #[test]
    fn non_utf8_aia_host_is_skipped() {
        let fetcher = Rc::new(RecordingFetcher::default());
        let source = source_for(Rc::clone(&fetcher));
        let cert = FakeCert {
            uris: vec![b"http://\xff.example.test/ca".to_vec()],
        };

        let request = source.async_get_issuers_of(&cert);

        assert!(request.is_none());
        assert!(fetcher.fetched.borrow().is_empty());
    }
}
