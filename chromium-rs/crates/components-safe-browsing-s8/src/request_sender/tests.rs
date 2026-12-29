// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/request_sender_unittest.cc`.
//!
//! The C++ tests run the request through a URL loader interceptor. Here a
//! scripted fetcher gives each request the next reply, and the task queue
//! runs the posted steps. No server signs anything, so the CUP verifier
//! rejects every response, as an unsigned response is rejected in C++.

use std::collections::VecDeque;
use std::path::Path;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TestClock;
use components_affiliations_s1::cup::MlDsa44Verifier;
use components_update_client_s1::network::{
    DownloadToFileCompleteCallback, NetworkFetcher, NetworkFetcherFactory,
    PostRequestCompleteCallback, ProgressCallback, ResponseStartedCallback,
};
use crypto_s1::primitives::Primitives;
use crypto_s1::reference::ReferencePrimitives;
use crypto_s2::kem::Kem;
use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary};
use third_party_api::crypto::SecureRandom;
use url_s2::gurl::GURL;

use super::*;

/// The URLs of the C++ tests.
const URL1: &str = "https://localhost2/path1";
const URL2: &str = "https://localhost2/path2";

/// One request that the fetcher got.
#[derive(Clone, Debug)]
struct Request {
    url: GURL,
    body: String,
    content_type: String,
    headers: BTreeMap<String, String>,
}

/// The reply that the fetcher gives to the next request.
#[derive(Clone)]
struct Reply {
    response_code: i32,
    body: Option<String>,
    net_error: i32,
    retry_after: i64,
}

impl Reply {
    /// A 200 response with `body` and the `X-Retry-After` value `retry_after`.
    fn ok(body: &str, retry_after: i64) -> Reply {
        Reply {
            response_code: 200,
            body: Some(body.to_owned()),
            net_error: 0,
            retry_after,
        }
    }

    /// A response with only a status code.
    fn status(response_code: i32) -> Reply {
        Reply {
            response_code,
            body: None,
            net_error: 0,
            retry_after: 0,
        }
    }
}

#[derive(Default)]
struct Network {
    replies: RefCell<VecDeque<Reply>>,
    requests: RefCell<Vec<Request>>,
}

/// Creates a fetcher for each request. The fetchers share the scripted
/// network.
struct FakeFactory(Rc<Network>);

impl NetworkFetcherFactory for FakeFactory {
    fn create(&self) -> Option<Box<dyn NetworkFetcher>> {
        Some(Box::new(FakeFetcher(self.0.clone())))
    }
}

struct FakeFetcher(Rc<Network>);

impl NetworkFetcher for FakeFetcher {
    fn post_request(
        &self,
        url: &GURL,
        post_data: &str,
        content_type: &str,
        post_additional_headers: &BTreeMap<String, String>,
        response_started_callback: ResponseStartedCallback,
        _progress_callback: ProgressCallback,
        post_request_complete_callback: PostRequestCompleteCallback,
    ) {
        self.0.requests.borrow_mut().push(Request {
            url: url.clone(),
            body: post_data.to_owned(),
            content_type: content_type.to_owned(),
            headers: post_additional_headers.clone(),
        });
        let reply = self
            .0
            .replies
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| Reply::ok("response", 0));
        (*response_started_callback)(reply.response_code, 0);
        post_request_complete_callback(reply.body, reply.net_error, "", "", "", reply.retry_after);
    }

    fn download_to_file(
        &self,
        _url: &GURL,
        _file_path: &Path,
        _response_started_callback: ResponseStartedCallback,
        _progress_callback: ProgressCallback,
        _download_to_file_complete_callback: DownloadToFileCompleteCallback,
    ) -> Box<dyn FnOnce()> {
        panic!("RequestSender does not download files");
    }
}

/// A key library for the CUP key. Every SubjectPublicKeyInfo is an ML-DSA-44
/// key, whose raw public key is the input. Everything else fails, as the
/// operations that CUP does not use.
struct FakeKeyLibrary;

impl KeyLibrary for FakeKeyLibrary {
    type Key = Vec<u8>;

    fn key_id(&self, _key: &Vec<u8>) -> KeyId {
        KeyId::MlDsa44
    }
    fn ec_curve(&self, _key: &Vec<u8>) -> Option<Curve> {
        None
    }
    fn key_bits(&self, _key: &Vec<u8>) -> usize {
        0
    }
    fn key_size(&self, _key: &Vec<u8>) -> usize {
        0
    }
    fn ec_order_bits(&self, _curve: Curve) -> usize {
        0
    }
    fn generate_rsa(&self, _bits: usize) -> Option<Vec<u8>> {
        None
    }
    fn generate(&self, _algorithm: Algorithm) -> Option<Vec<u8>> {
        None
    }
    fn private_key_info_from_bytes(
        &self,
        _input: &[u8],
        _algorithms: &[Algorithm],
    ) -> Option<Vec<u8>> {
        None
    }
    fn subject_public_key_info_from_bytes(
        &self,
        input: &[u8],
        _algorithms: &[Algorithm],
    ) -> Option<Vec<u8>> {
        Some(input.to_vec())
    }
    fn rsa_private_key_from_bytes(&self, _input: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn parse_ec_p256_private_key(&self, _input: &mut &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn ec_private_scalar_from_bytes(&self, _curve: Curve, _scalar: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn raw_private_key_from_bytes(&self, _algorithm: Algorithm, _raw: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn private_seed_from_bytes(&self, _algorithm: Algorithm, _seed: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn raw_public_key_from_bytes(&self, _algorithm: Algorithm, _raw: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn ec_uncompressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn ec_compressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn rsa_public_key_from_components(&self, _n: &[u8], _e: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn copy_public_key(&self, _key: &Vec<u8>) -> Option<Vec<u8>> {
        None
    }
    fn marshal_private_key(&self, _key: &Vec<u8>) -> Option<Vec<u8>> {
        None
    }
    fn marshal_public_key(&self, _key: &Vec<u8>) -> Option<Vec<u8>> {
        None
    }
    fn marshal_rsa_private_key(&self, _key: &Vec<u8>) -> Option<Vec<u8>> {
        None
    }
    fn marshal_ec_p256_private_key(&self, _key: &Vec<u8>) -> Option<Vec<u8>> {
        None
    }
    fn marshal_ec_private_scalar(&self, _key: &Vec<u8>) -> Option<Vec<u8>> {
        None
    }
    fn marshal_ec_uncompressed_point(&self, _key: &Vec<u8>) -> Option<Vec<u8>> {
        None
    }
    fn raw_private_key(&self, _key: &Vec<u8>) -> Option<Vec<u8>> {
        None
    }
    fn raw_public_key(&self, key: &Vec<u8>) -> Option<Vec<u8>> {
        Some(key.clone())
    }
    fn private_seed(&self, _key: &Vec<u8>) -> Option<Vec<u8>> {
        None
    }
    fn rsa_exponent(&self, _key: &Vec<u8>) -> Vec<u8> {
        Vec::new()
    }
    fn rsa_modulus(&self, _key: &Vec<u8>) -> Vec<u8> {
        Vec::new()
    }
    fn ecdh(&self, _ours: &Vec<u8>, _theirs: &Vec<u8>, _out: &mut [u8]) -> bool {
        false
    }
    fn x25519(&self, _out: &mut [u8; 32], _private_key: &[u8; 32], _peer: &[u8; 32]) -> bool {
        false
    }
    fn rsa_oaep_sha1_encrypt(&self, _key: &Vec<u8>, _plaintext: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn rsa_oaep_sha1_decrypt(&self, _key: &Vec<u8>, _ciphertext: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn kem_secret_len(&self, _kem: Kem) -> usize {
        0
    }
    fn kem_ciphertext_len(&self, _kem: Kem) -> usize {
        0
    }
    fn kem_decapsulate(
        &self,
        _kem: Kem,
        _key: &Vec<u8>,
        _ciphertext: &[u8],
        _secret: &mut [u8],
    ) -> bool {
        false
    }
    fn kem_encapsulate(
        &self,
        _kem: Kem,
        _key: &Vec<u8>,
        _ciphertext: &mut [u8],
        _secret: &mut [u8],
    ) -> bool {
        false
    }
    fn ecdsa_sig_from_der(&self, _der: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        None
    }
    fn ecdsa_sig_to_der(&self, _r: &[u8], _s: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

/// Random bytes that are all zero. Only the nonces use them.
struct ZeroRandom;

impl SecureRandom for ZeroRandom {
    fn fill(&self, out: &mut [u8]) {
        out.fill(0);
    }
}

/// A verifier that accepts no signature.
struct RejectAll;

impl MlDsa44Verifier for RejectAll {
    fn verify(&self, _public_key: &[u8], _message: &[u8], _signature: &[u8]) -> bool {
        false
    }
}

struct TestCrypto {
    random: ZeroRandom,
    verifier: RejectAll,
}

impl CupCrypto for TestCrypto {
    fn primitives(&self) -> &dyn Primitives {
        &ReferencePrimitives
    }
    fn random(&self) -> &dyn SecureRandom {
        &self.random
    }
    fn verifier(&self) -> &dyn MlDsa44Verifier {
        &self.verifier
    }
}

struct Harness {
    queue: Rc<TaskQueue>,
    network: Rc<Network>,
    histograms: Histograms,
    sender: Rc<RequestSender>,
    results: Rc<RefCell<Vec<(i32, String, i32)>>>,
}

fn harness(replies: Vec<Reply>) -> Harness {
    let queue = Rc::new(TaskQueue::default());
    let network = Rc::new(Network::default());
    *network.replies.borrow_mut() = replies.into();
    let histograms = Histograms::default();
    let context = RequestSenderContext {
        fetcher_factory: Rc::new(FakeFactory(network.clone())),
        task_runner: queue.clone(),
        clock: Rc::new(TestClock::default()),
        histograms: histograms.clone(),
        crypto: Rc::new(TestCrypto {
            random: ZeroRandom,
            verifier: RejectAll,
        }),
    };
    let sender = RequestSender::new(context, &FakeKeyLibrary);
    Harness {
        queue,
        network,
        histograms,
        sender,
        results: Rc::new(RefCell::new(Vec::new())),
    }
}

/// Sends `body` to `urls` and runs the posted steps until they are done.
fn send(
    h: &Harness,
    urls: Vec<GURL>,
    headers: BTreeMap<String, String>,
    body: &str,
    use_signing: bool,
) {
    let results = h.results.clone();
    let _cancel = h.sender.send(
        urls,
        headers,
        body.to_owned(),
        use_signing,
        Box::new(move |error, response, retry_after_sec| {
            results
                .borrow_mut()
                .push((error, response.to_owned(), retry_after_sec));
        }),
    );
    h.queue.run_until_idle();
}

/// The one result of a send.
fn single_result(h: &Harness) -> (i32, String, i32) {
    let results = h.results.borrow();
    assert_eq!(results.len(), 1, "the callback runs once");
    results[0].clone()
}

fn interactivity_headers(is_foreground: bool) -> BTreeMap<String, String> {
    let mut headers = BTreeMap::new();
    headers.insert(
        "X-Goog-Update-Interactivity".to_owned(),
        if is_foreground { "fg" } else { "bg" }.to_owned(),
    );
    headers
}

fn gurl(spec: &str) -> GURL {
    url_parse_s1::gurl(spec)
}

// Tests that when a request to the first url succeeds, the subsequent urls are
// not tried. The C++ test checks the body of the reply by its size (434
// bytes); this port uses a body of its own, as the reply file is not in the
// source tree, and checks that the body reaches the caller.
#[test]
fn request_send_success() {
    for is_foreground in [true, false] {
        let h = harness(vec![Reply::ok("test response", 6000)]);
        send(
            &h,
            vec![gurl(URL1), gurl(URL2)],
            interactivity_headers(is_foreground),
            "test",
            false,
        );

        let requests = h.network.requests.borrow();
        assert_eq!(requests.len(), 1, "only the first url is tried");
        assert_eq!(requests[0].url, gurl(URL1));
        assert_eq!(requests[0].body, "test");
        assert_eq!(
            requests[0].headers.get("X-Goog-Update-Interactivity"),
            Some(&if is_foreground { "fg" } else { "bg" }.to_owned())
        );
        assert_eq!(requests[0].content_type, "application/json");
        drop(requests);

        // The response is reported with the X-Retry-After value, which is
        // honored because the URL is secure.
        assert_eq!(single_result(&h), (0, "test response".to_owned(), 6000));
    }
}

// Tests that the request succeeds using the second url after the first url
// has failed.
#[test]
fn request_send_success_with_fallback() {
    let h = harness(vec![Reply::status(403), Reply::ok("test response", 0)]);
    send(
        &h,
        vec![gurl(URL1), gurl(URL2)],
        BTreeMap::new(),
        "test",
        false,
    );

    let requests = h.network.requests.borrow();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].url, gurl(URL1));
    assert_eq!(requests[1].url, gurl(URL2));
    assert_eq!(requests[0].body, "test");
    assert_eq!(requests[1].body, "test");
    drop(requests);

    assert_eq!(single_result(&h).0, 0);
}

// Tests that the request fails when both urls have failed.
#[test]
fn request_send_failed() {
    let h = harness(vec![Reply::status(403), Reply::status(403)]);
    send(
        &h,
        vec![gurl(URL1), gurl(URL2)],
        BTreeMap::new(),
        "test",
        false,
    );

    let requests = h.network.requests.borrow();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].url, gurl(URL1));
    assert_eq!(requests[1].url, gurl(URL2));
    drop(requests);

    assert_eq!(single_result(&h).0, 403);
}

// Tests that the request fails when no urls are provided.
#[test]
fn request_send_failed_no_urls() {
    let h = harness(Vec::new());
    send(&h, Vec::new(), BTreeMap::new(), "test", false);

    assert_eq!(single_result(&h).0, -10002);
    assert!(h.network.requests.borrow().is_empty());
}

// Tests that a CUP request fails if the response is not signed.
#[test]
fn request_send_cup_error() {
    let h = harness(vec![Reply::ok("response", 0)]);
    send(&h, vec![gurl(URL1)], BTreeMap::new(), "test", true);

    {
        let requests = h.network.requests.borrow();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].body, "test");
    }
    let (error, response, _) = single_result(&h);
    assert_eq!(error, -10000);
    assert!(response.is_empty());

    assert_eq!(
        h.histograms.samples("UpdateClient.CupValidationResult"),
        vec![0]
    );
    assert_eq!(h.histograms.total("UpdateClient.CupValidationTime"), 1);
}

#[test]
fn retry_after_sec_clamped() {
    let h = harness(vec![Reply::ok("response", 100000)]);
    send(&h, vec![gurl(URL1)], BTreeMap::new(), "test", true);

    let (error, _, retry_after_sec) = single_result(&h);
    assert_eq!(error, -10000);
    // Clamped to 24 hours.
    assert_eq!(retry_after_sec, 86400);
}

#[test]
fn retry_after_sec_not_honored_for_http() {
    let urls = vec![gurl("http://localhost2/path1")];
    let h = harness(vec![Reply::ok("response", 6000)]);
    send(&h, urls, BTreeMap::new(), "test", false);

    let (error, _, retry_after_sec) = single_result(&h);
    assert_eq!(error, 0);
    assert_eq!(retry_after_sec, -1);
}

#[test]
fn cup_key_selection() {
    let h = harness(vec![Reply::ok("response", 0)]);
    send(&h, vec![gurl(URL1)], BTreeMap::new(), "test", true);

    let requests = h.network.requests.borrow();
    assert_eq!(requests.len(), 1);
    assert!(requests[0]
        .url
        .query()
        .starts_with(b"cup2key=ML-DSA-44-16:"));
}
