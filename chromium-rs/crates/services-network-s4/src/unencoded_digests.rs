// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/network/public/cpp/unencoded_digests.h and .cc.
//!
//! `mojom::UnencodedDigestsPtr` is `Option<UnencodedDigests>` in the caller
//! where the C++ pointer can be null. `ParseUnencodedDigestsFromHeaders`
//! always returns a value, as the C++ does. `GURL` is the mojom `Url`, and
//! the `DevToolsObserver` is the mojom trait.

use chromium_mojom::services::network::public::mojom::devtools_observer::DevToolsObserver;
use chromium_mojom::services::network::public::mojom::integrity_algorithm::IntegrityAlgorithm;
use chromium_mojom::services::network::public::mojom::integrity_metadata::IntegrityMetadata;
use chromium_mojom::services::network::public::mojom::unencoded_digest::{
    UnencodedDigestIssue, UnencodedDigests,
};
use chromium_mojom::url::mojom::url::Url;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::structured_headers::parse_dictionary;

/// `kUnencodedDigest`. The header name is compared by `GetNormalizedHeader`.
const kUnencodedDigest: &[u8] = b"unencoded-digest";
/// `kSha256Label`.
const kSha256Label: &str = "sha-256";
/// `kSha512Label`.
const kSha512Label: &str = "sha-512";
/// `kSha256DigestLength`.
const kSha256DigestLength: usize = 32;
/// `kSha512DigestLength`.
const kSha512DigestLength: usize = 64;

/// `ParseUnencodedDigestsFromHeaders`.
pub fn ParseUnencodedDigestsFromHeaders(headers: &HttpResponseHeaders) -> UnencodedDigests {
    let mut parsed_headers = UnencodedDigests::default();

    let Some(header) = headers.get_normalized_header(kUnencodedDigest) else {
        return parsed_headers;
    };

    let Some(dictionary) = parse_dictionary(&header) else {
        parsed_headers
            .issues
            .push(UnencodedDigestIssue::kMalformedDictionary);
        return parsed_headers;
    };

    for (key, value) in dictionary.members {
        let (algorithm, expected_length) = if key == kSha256Label {
            (IntegrityAlgorithm::kSha256, kSha256DigestLength)
        } else if key == kSha512Label {
            (IntegrityAlgorithm::kSha512, kSha512DigestLength)
        } else {
            // We only accept SHA-256 and SHA-512; skip over digests using unknown
            // algorithm tokens.
            parsed_headers
                .issues
                .push(UnencodedDigestIssue::kUnknownAlgorithm);
            continue;
        };

        // Skip entries that cannot be parsed as byte sequences.
        let digest_bytes = value
            .get_if_item()
            .and_then(|item| item.item.get_if_byte_sequence());
        let Some(digest_bytes) = digest_bytes else {
            parsed_headers
                .issues
                .push(UnencodedDigestIssue::kIncorrectDigestType);
            continue;
        };

        if digest_bytes.len() != expected_length {
            parsed_headers
                .issues
                .push(UnencodedDigestIssue::kIncorrectDigestLength);
            continue;
        }

        parsed_headers.digests.push(IntegrityMetadata {
            algorithm,
            value: digest_bytes.to_vec(),
        });
    }

    parsed_headers
}

/// `ReportUnencodedDigestIssuesToDevtools`. `digests` is None for a null
/// pointer, and `devtools_observer` is None for a null observer.
pub fn ReportUnencodedDigestIssuesToDevtools(
    digests: Option<&UnencodedDigests>,
    devtools_observer: Option<&dyn DevToolsObserver>,
    devtools_request_id: &str,
    request_url: &Url,
) {
    let (Some(digests), Some(devtools_observer)) = (digests, devtools_observer) else {
        return;
    };
    if devtools_request_id.is_empty() {
        return;
    }

    for issue in &digests.issues {
        devtools_observer.on_unencoded_digest_error(
            devtools_request_id.to_owned(),
            request_url.clone(),
            *issue,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::strings::base64_decode;
    use chromium_mojom::bindings::PendingReceiver;
    use chromium_mojom::services::network::public::mojom::client_security_state::ClientSecurityState;
    use chromium_mojom::services::network::public::mojom::connection_allowlist::ConnectionAllowlistIssue;
    use chromium_mojom::services::network::public::mojom::cookie_manager::{
        CookieAndLineWithAccessResult, CookieWithAccessResult,
    };
    use chromium_mojom::services::network::public::mojom::cors::CorsErrorStatus;
    use chromium_mojom::services::network::public::mojom::device_bound_sessions::DeviceBoundSessionWithUsage;
    use chromium_mojom::services::network::public::mojom::devtools_observer::{
        OtherPartitionInfo, URLRequestDevToolsInfo, URLResponseHeadDevToolsInfo,
    };
    use chromium_mojom::services::network::public::mojom::http_raw_headers::HttpRawHeaderPair;
    use chromium_mojom::services::network::public::mojom::ip_address_space::IPAddressSpace;
    use chromium_mojom::services::network::public::mojom::shared_dictionary_error::SharedDictionaryError;
    use chromium_mojom::services::network::public::mojom::sri_message_signature::SRIMessageSignatureIssue;
    use chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenOperationResult;
    use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
    use net_http_s1::http_response_headers::Builder;
    use net_http_s1::http_version::HttpVersion;
    use std::cell::RefCell;

    fn CreateTestMetadata(alg: IntegrityAlgorithm) -> IntegrityMetadata {
        let text = match alg {
            IntegrityAlgorithm::kSha512 => {
                "MJ7MSJwS1utMxA9QyQLytNDtd+5RGnx6m808qG1M2G+YndNbxf9JlnDaNCVbRbDP2DDoH2Bdz33FVC6TrpzXbw=="
            }
            _ => "uU0nuZNNPgilLlLX2n2r+sSE7+N6U4DukIj3rOLvzek=",
        };
        IntegrityMetadata {
            algorithm: alg,
            value: base64_decode(text).unwrap_or_default(),
        }
    }

    fn GetHeaders(digest: Option<&str>) -> std::sync::Arc<HttpResponseHeaders> {
        let mut builder = Builder::new(HttpVersion::new(1, 1), b"200");
        if let Some(digest) = digest {
            builder.add_header(b"Unencoded-Digest", digest.as_bytes());
        }
        builder.build()
    }

    fn parse(digest: Option<&str>) -> UnencodedDigests {
        ParseUnencodedDigestsFromHeaders(&GetHeaders(digest))
    }

    #[test]
    fn NoHeader() {
        let result = parse(None);
        assert_eq!(0, result.digests.len());
        assert_eq!(0, result.issues.len());
    }

    #[test]
    fn MalformedHeader() {
        use UnencodedDigestIssue::*;
        let cases = [
            // Malformed dictionaries:
            ("1", kMalformedDictionary),
            ("1.1", kMalformedDictionary),
            ("\"string\"", kMalformedDictionary),
            (
                ":lS/LFS0xbMKoQ0JWBZySc9ChRIZMbAuWO69kAVCb12k=:",
                kMalformedDictionary,
            ),
            ("?0", kMalformedDictionary),
            ("@12345", kMalformedDictionary),
            ("%\"Display string\"", kMalformedDictionary),
            ("A, List, Of, Tokens", kMalformedDictionary),
            ("(inner list of tokens)", kMalformedDictionary),
            // These should be kUnknownAlgorithm, but we don't support dates or
            // display strings:
            ("token=@12345", kMalformedDictionary),
            ("token=%\"Display string\"", kMalformedDictionary),
            // These should likewise be kIncorrectDigestType.
            ("sha-256=@12345", kMalformedDictionary),
            ("sha-256=%\"Display string\"", kMalformedDictionary),
            // Structured field labels must be lower-case:
            (
                "SHA-256=:uU0nuZNNPgilLlLX2n2r+sSE7+N6U4DukIj3rOLvzek=:",
                kMalformedDictionary,
            ),
            // Unknown algorithm labels:
            ("token", kUnknownAlgorithm),
            ("token=1", kUnknownAlgorithm),
            ("token=1.1", kUnknownAlgorithm),
            ("token=\"string\"", kUnknownAlgorithm),
            ("token=?0", kUnknownAlgorithm),
            (
                "token=:uU0nuZNNPgilLlLX2n2r+sSE7+N6U4DukIj3rOLvzek=:",
                kUnknownAlgorithm,
            ),
            ("token=(inner list of token)", kUnknownAlgorithm),
            (
                "sha-384=:uU0nuZNNPgilLlLX2n2r+sSE7+N6U4DukIj3rOLvzek=:",
                kUnknownAlgorithm,
            ),
            // Known algorithm labels, incorrect type:
            ("sha-256", kIncorrectDigestType),
            ("sha-256=1", kIncorrectDigestType),
            ("sha-256=1.1", kIncorrectDigestType),
            ("sha-256=\"string\"", kIncorrectDigestType),
            ("sha-256=?0", kIncorrectDigestType),
            ("sha-256=(inner list of token)", kIncorrectDigestType),
            // Known algorithm labels, incorrect digest length:
            ("sha-256=:YQ==:", kIncorrectDigestLength),
            ("sha-512=:YQ==:", kIncorrectDigestLength),
        ];
        for (digest, expected_error) in cases {
            let result = parse(Some(digest));
            assert_eq!(0, result.digests.len(), "{digest}");
            assert_eq!(1, result.issues.len(), "{digest}");
            assert_eq!(expected_error, result.issues[0], "{digest}");
        }
    }

    #[test]
    fn WellFormedHeaderWithSingleDigest() {
        use UnencodedDigestIssue::*;
        const SHA256: &str = "sha-256=:uU0nuZNNPgilLlLX2n2r+sSE7+N6U4DukIj3rOLvzek=:";
        const SHA512: &str = "sha-512=:MJ7MSJwS1utMxA9QyQLytNDtd+5RGnx6m808qG1M2G+YndNbxf9JlnDaNCVbRbDP2DDoH2Bdz33FVC6TrpzXbw==:";
        let cases: Vec<(String, IntegrityAlgorithm, Vec<UnencodedDigestIssue>)> = vec![
            (SHA256.to_owned(), IntegrityAlgorithm::kSha256, vec![]),
            (
                format!("sha-256=:YQ==:, {SHA256}"),
                IntegrityAlgorithm::kSha256,
                vec![],
            ),
            (
                format!("unknown-key=:YQ==:, {SHA256}"),
                IntegrityAlgorithm::kSha256,
                vec![kUnknownAlgorithm],
            ),
            (
                format!("{SHA256}, unknown-key=:YQ==:"),
                IntegrityAlgorithm::kSha256,
                vec![kUnknownAlgorithm],
            ),
            (SHA512.to_owned(), IntegrityAlgorithm::kSha512, vec![]),
            (
                format!("sha-512=:YQ==:, {SHA512}"),
                IntegrityAlgorithm::kSha512,
                vec![],
            ),
            (
                format!("unknown-key=:YQ==:, {SHA512}"),
                IntegrityAlgorithm::kSha512,
                vec![kUnknownAlgorithm],
            ),
            (
                format!("{SHA512}, unknown-key=:YQ==:"),
                IntegrityAlgorithm::kSha512,
                vec![kUnknownAlgorithm],
            ),
        ];
        for (digest, alg, errors) in cases {
            let result = parse(Some(&digest));
            assert_eq!(1, result.digests.len(), "{digest}");
            assert_eq!(errors, result.issues, "{digest}");
            assert_eq!(CreateTestMetadata(alg), result.digests[0], "{digest}");
        }
    }

    #[test]
    fn MultipleDigests() {
        use UnencodedDigestIssue::*;
        const SHA256: &str = "sha-256=:uU0nuZNNPgilLlLX2n2r+sSE7+N6U4DukIj3rOLvzek=:";
        const SHA512: &str = "sha-512=:MJ7MSJwS1utMxA9QyQLytNDtd+5RGnx6m808qG1M2G+YndNbxf9JlnDaNCVbRbDP2DDoH2Bdz33FVC6TrpzXbw==:";
        let cases = [
            (format!("{SHA256},{SHA512}"), vec![]),
            (
                format!("{SHA256},{SHA512},unknown=:YQ==:"),
                vec![kUnknownAlgorithm],
            ),
        ];
        for (digest, errors) in cases {
            let result = parse(Some(&digest));
            assert_eq!(2, result.digests.len(), "{digest}");
            assert_eq!(errors, result.issues, "{digest}");
            assert_eq!(
                CreateTestMetadata(IntegrityAlgorithm::kSha256),
                result.digests[0]
            );
            assert_eq!(
                CreateTestMetadata(IntegrityAlgorithm::kSha512),
                result.digests[1]
            );
        }
    }

    /// Records the unencoded digest errors. The other calls are not expected.
    #[derive(Default)]
    struct RecordingObserver {
        unencoded: RefCell<Vec<(String, Url, UnencodedDigestIssue)>>,
    }

    impl DevToolsObserver for RecordingObserver {
        fn on_raw_request(
            &self,
            _: String,
            _: Vec<CookieWithAccessResult>,
            _: Vec<HttpRawHeaderPair>,
            _: chromium_base::time::TimeTicks,
            _: Vec<DeviceBoundSessionWithUsage>,
            _: Option<ClientSecurityState>,
            _: Option<OtherPartitionInfo>,
            _: Option<
                chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
            >,
        ) {
            panic!("unexpected call");
        }
        fn on_raw_response(
            &self,
            _: String,
            _: Vec<CookieAndLineWithAccessResult>,
            _: Vec<HttpRawHeaderPair>,
            _: Option<String>,
            _: IPAddressSpace,
            _: i32,
            _: Option<chromium_mojom::services::network::public::mojom::cookie_partition_key::CookiePartitionKey>,
        ) {
            panic!("unexpected call");
        }
        fn on_early_hints_response(&self, _: String, _: Vec<HttpRawHeaderPair>) {
            panic!("unexpected call");
        }
        fn on_local_network_request(
            &self,
            _: Option<String>,
            _: Url,
            _: bool,
            _: IPAddressSpace,
            _: ClientSecurityState,
        ) {
            panic!("unexpected call");
        }
        fn on_cors_preflight_request(
            &self,
            _: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
            _: chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeaders,
            _: URLRequestDevToolsInfo,
            _: Url,
            _: String,
        ) {
            panic!("unexpected call");
        }
        fn on_cors_preflight_response(
            &self,
            _: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
            _: Url,
            _: URLResponseHeadDevToolsInfo,
        ) {
            panic!("unexpected call");
        }
        fn on_cors_preflight_request_completed(
            &self,
            _: chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken,
            _: URLLoaderCompletionStatus,
        ) {
            panic!("unexpected call");
        }
        fn on_trust_token_operation_done(&self, _: String, _: TrustTokenOperationResult) {
            panic!("unexpected call");
        }
        fn on_cors_error(
            &self,
            _: Option<String>,
            _: Option<chromium_mojom::url::mojom::origin::Origin>,
            _: Option<ClientSecurityState>,
            _: Url,
            _: CorsErrorStatus,
            _: bool,
        ) {
            panic!("unexpected call");
        }
        fn on_orb_error(&self, _: Option<String>, _: Url) {
            panic!("unexpected call");
        }
        fn on_shared_dictionary_error(&self, _: String, _: Url, _: SharedDictionaryError) {
            panic!("unexpected call");
        }
        fn on_sri_message_signature_issue(
            &self,
            _: String,
            _: Url,
            _: Vec<SRIMessageSignatureIssue>,
        ) {
            panic!("unexpected call");
        }
        fn on_unencoded_digest_error(
            &self,
            devtool_request_id: String,
            url: Url,
            issue: UnencodedDigestIssue,
        ) {
            self.unencoded
                .borrow_mut()
                .push((devtool_request_id, url, issue));
        }
        fn on_connection_allowlist_issue(&self, _: String, _: Url, _: ConnectionAllowlistIssue) {
            panic!("unexpected call");
        }
        fn clone(&self, _listener: PendingReceiver<dyn DevToolsObserver>) {
            panic!("unexpected call");
        }
    }

    fn url() -> Url {
        Url {
            url: "https://example.com/".to_owned(),
        }
    }

    #[test]
    fn ReportIssuesNullSafety() {
        let url = url();
        let digests_with_issues = UnencodedDigests {
            issues: vec![UnencodedDigestIssue::kMalformedDictionary],
            ..UnencodedDigests::default()
        };

        // Null `digests` with a non-null observer and non-empty request ID must
        // return early without notifying the observer.
        let observer = RecordingObserver::default();
        ReportUnencodedDigestIssuesToDevtools(None, Some(&observer), "devtools-id", &url);
        assert!(observer.unencoded.borrow().is_empty());

        // Null `devtools_observer` with non-empty issues and non-empty request ID.
        ReportUnencodedDigestIssuesToDevtools(
            Some(&digests_with_issues),
            None,
            "devtools-id",
            &url,
        );

        // Empty `devtools_request_id` with a non-null observer must return early.
        let observer = RecordingObserver::default();
        ReportUnencodedDigestIssuesToDevtools(
            Some(&digests_with_issues),
            Some(&observer),
            "",
            &url,
        );
        assert!(observer.unencoded.borrow().is_empty());
    }

    #[test]
    fn ReportIssuesToDevtools() {
        let url = url();
        let digests = UnencodedDigests {
            issues: vec![
                UnencodedDigestIssue::kMalformedDictionary,
                UnencodedDigestIssue::kUnknownAlgorithm,
            ],
            ..UnencodedDigests::default()
        };
        let observer = RecordingObserver::default();
        ReportUnencodedDigestIssuesToDevtools(Some(&digests), Some(&observer), "devtools-id", &url);
        assert_eq!(
            vec![
                (
                    "devtools-id".to_owned(),
                    url.clone(),
                    UnencodedDigestIssue::kMalformedDictionary
                ),
                (
                    "devtools-id".to_owned(),
                    url.clone(),
                    UnencodedDigestIssue::kUnknownAlgorithm
                ),
            ],
            *observer.unencoded.borrow()
        );
    }
}
