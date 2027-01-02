// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_relationship_verification/digital_asset_links_handler.{h,cc}`.
//!
//! The handler downloads the asset links file of a web domain and checks
//! whether it declares a relationship. The download is a trait
//! ([`SharedUrlLoaderFactory`]), and the DevTools console of the web contents
//! is a trait ([`DevToolsConsole`]).

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::rc::{Rc, Weak};

use chromium_base::value::{Dict, Value};
use net_base_s2::net_error_list::{
    ERR_ADDRESS_UNREACHABLE, ERR_CONNECTION_ABORTED, ERR_CONNECTION_CLOSED, ERR_CONNECTION_FAILED,
    ERR_CONNECTION_REFUSED, ERR_CONNECTION_RESET, ERR_CONNECTION_TIMED_OUT, ERR_EMPTY_RESPONSE,
    ERR_INTERNET_DISCONNECTED, ERR_NAME_NOT_RESOLVED, ERR_NETWORK_CHANGED,
    ERR_PROXY_CONNECTION_FAILED, ERR_TIMED_OUT, ERR_TUNNEL_CONNECTION_FAILED,
};
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `kDigitalAssetLinksCheckResponseKeyLinked`.
pub const DIGITAL_ASSET_LINKS_CHECK_RESPONSE_KEY_LINKED: &str = "linked";

/// `kNumNetworkRetries`: a request is retried once when the network changes.
const NUM_NETWORK_RETRIES: u32 = 1;

/// `kTrafficAnnotation`: the traffic annotation of the requests. The proto
/// text of the C++ is kept, though the tag only uses its unique id.
const TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
    StringLiteralToHash::new("digital_asset_links"),
    r#"
      semantics {
        sender: "Digital Asset Links Handler"
        description:
          "Digital Asset Links APIs allows any caller to check pre declared "
          "relationships between two assets which can be either web domains "
          "or native applications. This requests checks for a specific "
          "relationship declared by a web site with an Android application"
        trigger:
          "When the related application makes a claim to have the queried "
          "relationship with the web domain"
        data: "None"
        destination: WEBSITE
        internal {
          contacts {
            owners: "//components/content_relationship_verification/OWNERS"
          }
        }
        user_data {
          type: NONE
        }
        last_reviewed: "2024-09-03"
      }
      policy {
        cookies_allowed: NO
        setting: "Not user controlled. But the verification is a trusted API "
                 "that doesn't use user data"
        policy_exception_justification:
          "Not implemented, considered not useful as no content is being "
          "uploaded; this request merely downloads the resources on the web."
      }"#,
);

/// `kAssetLinksAbsolutePath`: where the asset links file is on a website.
const ASSET_LINKS_ABSOLUTE_PATH: &[u8] = b".well-known/assetlinks.json";

/// `RelationshipCheckResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationshipCheckResult {
    /// The relationship is declared.
    Success = 0,
    /// The relationship is not declared, or the file is not valid.
    Failure = 1,
    /// The file could not be downloaded because of a transient network error.
    NoConnection = 2,
}

/// `RelationshipCheckResultCallback`: called once with the result.
pub type RelationshipCheckResultCallback = Box<dyn FnOnce(RelationshipCheckResult)>;

/// The request that the handler sends to download the asset links file.
pub struct AssetLinksRequest {
    /// The URL of the asset links file.
    pub url: GURL,
    /// Cookies and client certificates are left out of the request.
    pub omit_credentials: bool,
    /// How often the request is retried.
    pub num_retries: u32,
    /// `SimpleURLLoader::RetryMode::RETRY_ON_NETWORK_CHANGE`: the retries
    /// happen when the network changes. Set on every request.
    pub retry_on_network_change: bool,
    /// The traffic annotation of the request.
    pub traffic_annotation: NetworkTrafficAnnotationTag,
}

/// The result of downloading a text file, as `network::SimpleURLLoader`
/// reports it.
pub struct DownloadResult {
    /// The HTTP response code, or -1 when the response has no headers.
    pub response_code: i32,
    /// The network error of the request. `net::OK` is 0.
    pub net_error: i32,
    /// The body. It is `None` when the request failed at the network level.
    /// The bytes are not checked to be UTF-8.
    pub body: Option<Vec<u8>>,
}

/// The shared URL loader factory of the network service. `download_to_string`
/// calls `callback` once, with the result of the download.
pub trait SharedUrlLoaderFactory {
    /// Downloads the body of `request` to a string, then calls `callback`.
    fn download_to_string(
        &self,
        request: AssetLinksRequest,
        callback: Box<dyn FnOnce(DownloadResult)>,
    );
}

/// The DevTools console of a web contents, at warning level.
pub trait DevToolsConsole {
    /// `AddMessageToConsole` of the primary main frame, with
    /// `blink::mojom::ConsoleMessageLevel::kWarning`.
    fn add_warning_message(&self, message: &str);
}

/// A handler class for sending REST API requests to the DigitalAssetLinks web
/// end point. See
/// <https://developers.google.com/digital-asset-links/v1/getting-started>.
pub struct DigitalAssetLinksHandler {
    /// Shared with the callbacks of the downloads. A callback that finds the
    /// handler gone does not run, as the C++ weak pointer does.
    state: Rc<HandlerState>,
}

/// The state that the callbacks of the downloads use.
struct HandlerState {
    shared_url_loader_factory: Rc<dyn SharedUrlLoaderFactory>,
    /// `base::WeakPtr<content::WebContents>`. Messages go to the log when the
    /// web contents is gone or was never given.
    web_contents: Option<Weak<dyn DevToolsConsole>>,
}

/// The target values of a check: every key needs one of its values.
type TargetValues = BTreeMap<String, BTreeSet<String>>;

impl DigitalAssetLinksHandler {
    /// `DigitalAssetLinksHandler(factory, web_contents)`. The web contents are
    /// used for logging messages to DevTools; `None` logs to the log instead.
    pub fn new(
        factory: Rc<dyn SharedUrlLoaderFactory>,
        web_contents: Option<&Rc<dyn DevToolsConsole>>,
    ) -> Self {
        Self {
            state: Rc::new(HandlerState {
                shared_url_loader_factory: factory,
                web_contents: web_contents.map(Rc::downgrade),
            }),
        }
    }

    /// `CheckDigitalAssetLinkRelationshipForAndroidApp`. Returns false, and
    /// does not call `callback`, when the URL of the asset links file is not
    /// valid.
    pub fn check_digital_asset_link_relationship_for_android_app(
        &self,
        web_domain: &Origin,
        relationship: &str,
        fingerprints: Vec<String>,
        package: &str,
        callback: RelationshipCheckResultCallback,
    ) -> bool {
        let mut target_values = TargetValues::new();
        target_values.insert(
            "package_name".to_string(),
            BTreeSet::from([package.to_string()]),
        );
        self.check_digital_asset_link_relationship(
            web_domain,
            relationship,
            Some(fingerprints),
            target_values,
            callback,
        )
    }

    /// `CheckDigitalAssetLinkRelationshipForWebApk`.
    pub fn check_digital_asset_link_relationship_for_web_apk(
        &self,
        web_domain: &Origin,
        manifest_url: &str,
        callback: RelationshipCheckResultCallback,
    ) -> bool {
        let mut target_values = TargetValues::new();
        target_values.insert("namespace".to_string(), BTreeSet::from(["web".to_string()]));
        target_values.insert(
            "site".to_string(),
            BTreeSet::from([manifest_url.to_string()]),
        );
        self.check_digital_asset_link_relationship(
            web_domain,
            "delegate_permission/common.query_webapk",
            None,
            target_values,
            callback,
        )
    }

    /// `CheckDigitalAssetLinkRelationship`: the generic checker. The
    /// `fingerprints`, when given, must all be in the statement.
    fn check_digital_asset_link_relationship(
        &self,
        web_domain: &Origin,
        relationship: &str,
        fingerprints: Option<Vec<String>>,
        target_values: TargetValues,
        callback: RelationshipCheckResultCallback,
    ) -> bool {
        let request_url = get_url_for_asset_links(web_domain);
        if !request_url.is_valid() {
            return false;
        }

        let request = AssetLinksRequest {
            url: request_url,
            omit_credentials: true,
            num_retries: NUM_NETWORK_RETRIES,
            retry_on_network_change: true,
            traffic_annotation: TRAFFIC_ANNOTATION,
        };
        let weak_state = Rc::downgrade(&self.state);
        let relationship = relationship.to_string();
        self.state.shared_url_loader_factory.download_to_string(
            request,
            Box::new(move |download| {
                if let Some(state) = weak_state.upgrade() {
                    state.on_url_load_complete(
                        download,
                        &relationship,
                        fingerprints,
                        &target_values,
                        callback,
                    );
                }
            }),
        );
        true
    }
}

impl HandlerState {
    /// `AddMessageToConsole`: to the DevTools console of the web contents, or
    /// to the log when there is none.
    fn add_message_to_console(&self, message: &str) {
        match self.web_contents.as_ref().and_then(Weak::upgrade) {
            Some(console) => console.add_warning_message(message),
            None => log_warning(message),
        }
    }

    /// `OnURLLoadComplete`: checks the downloaded file and calls `callback`.
    fn on_url_load_complete(
        &self,
        download: DownloadResult,
        relationship: &str,
        fingerprints: Option<Vec<String>>,
        target_values: &TargetValues,
        callback: RelationshipCheckResultCallback,
    ) {
        let response_code = download.response_code;
        let body = match download.body {
            Some(body) if response_code == HttpStatusCode::HTTP_OK.0 => body,
            _ => {
                if is_transient_network_error(download.net_error, response_code) {
                    self.add_message_to_console("Digital Asset Links connection failed.");
                    callback(RelationshipCheckResult::NoConnection);
                    return;
                }
                self.add_message_to_console(&format!(
                    "Digital Asset Links endpoint responded with code {response_code}."
                ));
                callback(RelationshipCheckResult::Failure);
                return;
            }
        };

        // The parser of chromium-base does not return the error message of
        // `JSONReader`, so the message after the colon is empty.
        let parsed = std::str::from_utf8(&body).ok().and_then(Value::from_json);
        let Some(parsed) = parsed else {
            self.add_message_to_console(
                "Digital Asset Links response parsing failed with message: ",
            );
            callback(RelationshipCheckResult::Failure);
            return;
        };
        let Some(statement_list) = parsed.as_list() else {
            self.add_message_to_console("Statement List is not a list.");
            callback(RelationshipCheckResult::Failure);
            return;
        };

        // Only the failures of the statements are reported, and only if none
        // of them matches.
        let mut failures: Vec<String> = Vec::new();
        for statement in statement_list {
            let Some(statement_dict) = statement.as_dict() else {
                failures.push("Statement is not a dictionary.".to_string());
                continue;
            };
            if !statement_has_matching_relationship(statement_dict, relationship) {
                failures.push("Statement failure matching relationship.".to_string());
                continue;
            }
            if let Some(fingerprints) = &fingerprints {
                if !statement_has_matching_fingerprint(statement_dict, fingerprints) {
                    failures.push("Statement failure matching fingerprint.".to_string());
                    continue;
                }
            }
            let mut failed_target_check = false;
            for (key, values) in target_values {
                if !statement_has_matching_target_value(statement_dict, key, values) {
                    failures.push(format!("Statement failure matching {key}."));
                    failed_target_check = true;
                    break;
                }
            }
            if failed_target_check {
                continue;
            }
            callback(RelationshipCheckResult::Success);
            return;
        }

        for failure_reason in &failures {
            self.add_message_to_console(failure_reason);
        }
        callback(RelationshipCheckResult::Failure);
    }
}

/// `GetUrlForAssetLinks`: the asset links file of the origin.
fn get_url_for_asset_links(origin: &Origin) -> GURL {
    let deps = Url::default();
    origin
        .get_url(&deps)
        .resolve(&deps, ASSET_LINKS_ABSOLUTE_PATH)
}

/// `IsTransientNetworkError`: whether a retry later may succeed.
fn is_transient_network_error(net_error: i32, response_code: i32) -> bool {
    if matches!(
        net_error,
        ERR_INTERNET_DISCONNECTED
            | ERR_NAME_NOT_RESOLVED
            | ERR_TIMED_OUT
            | ERR_CONNECTION_TIMED_OUT
            | ERR_CONNECTION_RESET
            | ERR_CONNECTION_CLOSED
            | ERR_CONNECTION_REFUSED
            | ERR_CONNECTION_ABORTED
            | ERR_CONNECTION_FAILED
            | ERR_PROXY_CONNECTION_FAILED
            | ERR_TUNNEL_CONNECTION_FAILED
            | ERR_ADDRESS_UNREACHABLE
            | ERR_NETWORK_CHANGED
            | ERR_EMPTY_RESPONSE
    ) {
        return true;
    }
    response_code == HttpStatusCode::HTTP_BAD_GATEWAY.0
        || response_code == HttpStatusCode::HTTP_SERVICE_UNAVAILABLE.0
        || response_code == HttpStatusCode::HTTP_GATEWAY_TIMEOUT.0
}

/// `StatementHasMatchingRelationship`.
fn statement_has_matching_relationship(statement: &Dict, target_relation: &str) -> bool {
    let Some(relations) = statement.get("relation").and_then(Value::as_list) else {
        return false;
    };
    relations
        .iter()
        .any(|relation| relation.as_str() == Some(target_relation))
}

/// `StatementHasMatchingTargetValue`: the `target` of the statement has one of
/// `target_value` under `target_key`.
fn statement_has_matching_target_value(
    statement: &Dict,
    target_key: &str,
    target_value: &BTreeSet<String>,
) -> bool {
    let Some(target) = statement.get("target").and_then(Value::as_dict) else {
        return false;
    };
    target
        .get(target_key)
        .and_then(Value::as_str)
        .is_some_and(|package| target_value.contains(package))
}

/// `StatementHasMatchingFingerprint`: every fingerprint is in
/// `target.sha256_cert_fingerprints`.
fn statement_has_matching_fingerprint(statement: &Dict, target_fingerprints: &[String]) -> bool {
    let Some(fingerprints) = statement
        .get("target")
        .and_then(Value::as_dict)
        .and_then(|target| target.get("sha256_cert_fingerprints"))
        .and_then(Value::as_list)
    else {
        return false;
    };
    target_fingerprints.iter().all(|target_fingerprint| {
        fingerprints
            .iter()
            .any(|fingerprint| fingerprint.as_str() == Some(target_fingerprint.as_str()))
    })
}

/// `LOG(WARNING)`, for the messages that have no DevTools console.
fn log_warning(message: &str) {
    let _ = writeln!(std::io::stderr(), "WARNING: {message}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::net_error_list::ERR_ABORTED;
    use std::cell::RefCell;

    const STATEMENT_LIST: &str = r#"
[{
  "relation": ["other_relationship"],
  "target": {
    "namespace": "android_app",
    "package_name": "com.peter.trustedpetersactivity",
    "sha256_cert_fingerprints": [
      "FA:2A:03:CB:38:9C:F3:BE:28:E3:CA:7F:DA:2E:FA:4F:4A:96:F3:BC:45:2C:08:A2:16:A1:5D:FD:AB:46:BC:9D"
    ]
  }
}, {
  "relation": ["delegate_permission/common.handle_all_urls"],
  "target": {
    "namespace": "android_app",
    "package_name": "com.example.firstapp",
    "sha256_cert_fingerprints": [
      "64:2F:D4:BE:1C:4D:F8:36:2E:D3:50:C4:69:53:96:A1:3D:14:0A:23:AD:2F:BF:EB:6E:C6:E4:64:54:3B:34:C1"
    ]
  }
}, {
  "relation": ["multiple_fingerprints"],
  "target": {
    "namespace": "android_app",
    "package_name": "com.example.muliple_fingerprints",
    "sha256_cert_fingerprints": [
      "64:2F:D4:BE:1C:4D:F8:36:2E:D3:50:C4:69:53:96:A1:3D:14:0A:23:AD:2F:BF:EB:6E:C6:E4:64:54:3B:34:C1",
      "FA:2A:03:CB:38:9C:F3:BE:28:E3:CA:7F:DA:2E:FA:4F:4A:96:F3:BC:45:2C:08:A2:16:A1:5D:FD:AB:46:BC:9D",
      "FA:2A:03:CB:38:9C:F3:BE:28:E3:CA:7F:DA:2E:FA:4F:4A:96:F3:BC:45:2C:08:A2:16:A1:5D:FD:AB:46:BC:EE"
    ]
  }
}, {
  "relation": ["delegate_permission/common.query_webapk"],
  "target": {
    "namespace": "web",
    "site": "https://example2.com/manifest.json"
  }
}]
"#;

    const DOMAIN: &str = "https://www.example.com";
    const VALID_PACKAGE: &str = "com.example.firstapp";
    const VALID_RELATION: &str = "delegate_permission/common.handle_all_urls";
    const MULTIPLE_FINGERPRINT_1: &str =
        "64:2F:D4:BE:1C:4D:F8:36:2E:D3:50:C4:69:53:96:A1:3D:14:0A:23:AD:2F:BF:EB:6E:C6:E4:64:54:3B:34:C1";
    const MULTIPLE_FINGERPRINT_2: &str =
        "FA:2A:03:CB:38:9C:F3:BE:28:E3:CA:7F:DA:2E:FA:4F:4A:96:F3:BC:45:2C:08:A2:16:A1:5D:FD:AB:46:BC:9D";

    fn valid_fingerprint() -> Vec<String> {
        vec![MULTIPLE_FINGERPRINT_1.to_string()]
    }

    /// The fake network of the tests. A request waits until a response is
    /// added for it.
    type PendingRequest = (AssetLinksRequest, Box<dyn FnOnce(DownloadResult)>);

    #[derive(Default)]
    struct FakeFactory {
        pending: RefCell<Vec<PendingRequest>>,
    }

    impl SharedUrlLoaderFactory for FakeFactory {
        fn download_to_string(
            &self,
            request: AssetLinksRequest,
            callback: Box<dyn FnOnce(DownloadResult)>,
        ) {
            self.pending.borrow_mut().push((request, callback));
        }
    }

    /// Answers the first pending request and returns its URL. The body is
    /// absent when the network error is not `net::OK`, as
    /// `SimpleURLLoader` reports it.
    fn add_error_response(factory: &FakeFactory, net_error: i32, response_code: i32) -> GURL {
        let (request, callback) = factory.pending.borrow_mut().remove(0);
        let url = request.url;
        let body = (net_error == 0).then(Vec::new);
        callback(DownloadResult {
            response_code,
            net_error,
            body,
        });
        url
    }

    /// Answers the first pending request with `body` and HTTP 200.
    fn add_response(factory: &FakeFactory, body: &str) -> GURL {
        let (request, callback) = factory.pending.borrow_mut().remove(0);
        let url = request.url;
        callback(DownloadResult {
            response_code: HttpStatusCode::HTTP_OK.0,
            net_error: 0,
            body: Some(body.as_bytes().to_vec()),
        });
        url
    }

    fn testing_origin() -> Origin {
        Origin::create(&Url::default(), &url_parse_s1::gurl(DOMAIN))
    }

    fn multiple_fingerprints_origin() -> Origin {
        Origin::create_from_normalized_tuple(b"https".to_vec(), b"www.example.com".to_vec(), 443)
    }

    /// The callback of a check: it records each result.
    fn recording_callback(
        results: &Rc<RefCell<Vec<RelationshipCheckResult>>>,
    ) -> RelationshipCheckResultCallback {
        let results = Rc::clone(results);
        Box::new(move |result| results.borrow_mut().push(result))
    }

    fn new_results() -> Rc<RefCell<Vec<RelationshipCheckResult>>> {
        Rc::new(RefCell::new(Vec::new()))
    }

    fn handler_for(factory: &Rc<FakeFactory>) -> DigitalAssetLinksHandler {
        let factory: Rc<dyn SharedUrlLoaderFactory> = Rc::clone(factory) as _;
        DigitalAssetLinksHandler::new(factory, None)
    }

    #[test]
    fn correct_asset_links_url() {
        let factory = Rc::new(FakeFactory::default());
        let results = new_results();
        let handler = handler_for(&factory);
        assert!(
            handler.check_digital_asset_link_relationship_for_android_app(
                &testing_origin(),
                VALID_RELATION,
                valid_fingerprint(),
                VALID_PACKAGE,
                recording_callback(&results),
            )
        );
        let request_url = add_response(&factory, "");
        assert_eq!(
            request_url.spec(),
            "https://www.example.com/.well-known/assetlinks.json".as_bytes()
        );
    }

    #[test]
    fn request_options() {
        // `kNumNetworkRetries` and `RETRY_ON_NETWORK_CHANGE`, with the
        // credentials left out.
        let factory = Rc::new(FakeFactory::default());
        let results = new_results();
        let handler = handler_for(&factory);
        handler.check_digital_asset_link_relationship_for_android_app(
            &testing_origin(),
            VALID_RELATION,
            valid_fingerprint(),
            VALID_PACKAGE,
            recording_callback(&results),
        );
        let pending = factory.pending.borrow();
        let request = &pending[0].0;
        assert_eq!(request.num_retries, 1);
        assert!(request.retry_on_network_change);
        assert!(request.omit_credentials);
    }

    #[test]
    fn positive_response() {
        let factory = Rc::new(FakeFactory::default());
        let results = new_results();
        let handler = handler_for(&factory);
        handler.check_digital_asset_link_relationship_for_android_app(
            &testing_origin(),
            VALID_RELATION,
            valid_fingerprint(),
            VALID_PACKAGE,
            recording_callback(&results),
        );
        add_response(&factory, STATEMENT_LIST);
        assert_eq!(*results.borrow(), [RelationshipCheckResult::Success]);
    }

    #[test]
    fn package_mismatch() {
        let factory = Rc::new(FakeFactory::default());
        let results = new_results();
        let handler = handler_for(&factory);
        handler.check_digital_asset_link_relationship_for_android_app(
            &testing_origin(),
            VALID_RELATION,
            valid_fingerprint(),
            "evil.package",
            recording_callback(&results),
        );
        add_response(&factory, STATEMENT_LIST);
        assert_eq!(*results.borrow(), [RelationshipCheckResult::Failure]);
    }

    #[test]
    fn signature_mismatch() {
        let factory = Rc::new(FakeFactory::default());
        let results = new_results();
        let handler = handler_for(&factory);
        let valid_fingerprints = vec!["66:66:66:66:66:66".to_string()];
        handler.check_digital_asset_link_relationship_for_android_app(
            &testing_origin(),
            VALID_RELATION,
            valid_fingerprints,
            VALID_PACKAGE,
            recording_callback(&results),
        );
        add_response(&factory, STATEMENT_LIST);
        assert_eq!(*results.borrow(), [RelationshipCheckResult::Failure]);
    }

    #[test]
    fn relationship_mismatch() {
        let factory = Rc::new(FakeFactory::default());
        let results = new_results();
        let handler = handler_for(&factory);
        handler.check_digital_asset_link_relationship_for_android_app(
            &testing_origin(),
            "take_firstborn_child",
            valid_fingerprint(),
            VALID_PACKAGE,
            recording_callback(&results),
        );
        add_response(&factory, STATEMENT_LIST);
        assert_eq!(*results.borrow(), [RelationshipCheckResult::Failure]);
    }

    #[test]
    fn statement_isolation() {
        // Ensure we don't merge separate statements together.
        let factory = Rc::new(FakeFactory::default());
        let results = new_results();
        let handler = handler_for(&factory);
        handler.check_digital_asset_link_relationship_for_android_app(
            &testing_origin(),
            "other_relationship",
            valid_fingerprint(),
            VALID_PACKAGE,
            recording_callback(&results),
        );
        add_response(&factory, STATEMENT_LIST);
        assert_eq!(*results.borrow(), [RelationshipCheckResult::Failure]);
    }

    /// Runs one check, answers it with `body`, and returns the results.
    fn check_with_body(body: &str) -> Vec<RelationshipCheckResult> {
        let factory = Rc::new(FakeFactory::default());
        let results = new_results();
        let handler = handler_for(&factory);
        handler.check_digital_asset_link_relationship_for_android_app(
            &testing_origin(),
            VALID_RELATION,
            valid_fingerprint(),
            VALID_PACKAGE,
            recording_callback(&results),
        );
        add_response(&factory, body);
        let results = results.borrow().clone();
        results
    }

    #[test]
    fn bad_asset_links_empty() {
        assert_eq!(check_with_body(""), [RelationshipCheckResult::Failure]);
    }

    #[test]
    fn bad_asset_links_not_list() {
        assert_eq!(
            check_with_body(r#"{ "key": "value"}"#),
            [RelationshipCheckResult::Failure]
        );
    }

    #[test]
    fn bad_asset_links_statement_not_dict() {
        assert_eq!(
            check_with_body("[ [], [] ]"),
            [RelationshipCheckResult::Failure]
        );
    }

    #[test]
    fn bad_asset_links_missing_fields() {
        assert_eq!(
            check_with_body(r#"[ { "target" : {} } ]"#),
            [RelationshipCheckResult::Failure]
        );
    }

    #[test]
    fn bad_request() {
        let factory = Rc::new(FakeFactory::default());
        let results = new_results();
        let handler = handler_for(&factory);
        handler.check_digital_asset_link_relationship_for_android_app(
            &testing_origin(),
            VALID_RELATION,
            valid_fingerprint(),
            VALID_PACKAGE,
            recording_callback(&results),
        );
        add_error_response(&factory, 0, HttpStatusCode::HTTP_BAD_REQUEST.0);
        assert_eq!(*results.borrow(), [RelationshipCheckResult::Failure]);
    }

    #[test]
    fn network_error() {
        let factory = Rc::new(FakeFactory::default());
        let results = new_results();
        let handler = handler_for(&factory);
        handler.check_digital_asset_link_relationship_for_android_app(
            &testing_origin(),
            VALID_RELATION,
            valid_fingerprint(),
            VALID_PACKAGE,
            recording_callback(&results),
        );
        add_error_response(&factory, ERR_ABORTED, HttpStatusCode::HTTP_OK.0);
        assert_eq!(*results.borrow(), [RelationshipCheckResult::Failure]);
    }

    #[test]
    fn handle_transient_error() {
        // (net error, response code) of `TransientErrorTestCase`.
        let cases: [(i32, i32); 17] = [
            (ERR_INTERNET_DISCONNECTED, HttpStatusCode::HTTP_OK.0),
            (ERR_NAME_NOT_RESOLVED, HttpStatusCode::HTTP_OK.0),
            (ERR_TIMED_OUT, HttpStatusCode::HTTP_OK.0),
            (ERR_CONNECTION_TIMED_OUT, HttpStatusCode::HTTP_OK.0),
            (ERR_CONNECTION_RESET, HttpStatusCode::HTTP_OK.0),
            (ERR_CONNECTION_CLOSED, HttpStatusCode::HTTP_OK.0),
            (ERR_CONNECTION_REFUSED, HttpStatusCode::HTTP_OK.0),
            (ERR_CONNECTION_ABORTED, HttpStatusCode::HTTP_OK.0),
            (ERR_CONNECTION_FAILED, HttpStatusCode::HTTP_OK.0),
            (ERR_PROXY_CONNECTION_FAILED, HttpStatusCode::HTTP_OK.0),
            (ERR_TUNNEL_CONNECTION_FAILED, HttpStatusCode::HTTP_OK.0),
            (ERR_ADDRESS_UNREACHABLE, HttpStatusCode::HTTP_OK.0),
            (ERR_NETWORK_CHANGED, HttpStatusCode::HTTP_OK.0),
            (ERR_EMPTY_RESPONSE, HttpStatusCode::HTTP_OK.0),
            (0, HttpStatusCode::HTTP_BAD_GATEWAY.0),
            (0, HttpStatusCode::HTTP_SERVICE_UNAVAILABLE.0),
            (0, HttpStatusCode::HTTP_GATEWAY_TIMEOUT.0),
        ];
        for (net_error, response_code) in cases {
            let factory = Rc::new(FakeFactory::default());
            let results = new_results();
            let handler = handler_for(&factory);
            handler.check_digital_asset_link_relationship_for_android_app(
                &testing_origin(),
                VALID_RELATION,
                valid_fingerprint(),
                VALID_PACKAGE,
                recording_callback(&results),
            );
            add_error_response(&factory, net_error, response_code);
            assert_eq!(
                *results.borrow(),
                [RelationshipCheckResult::NoConnection],
                "net error {net_error}, response code {response_code}"
            );
        }
    }

    #[test]
    fn web_apk_positive_response() {
        let factory = Rc::new(FakeFactory::default());
        let results = new_results();
        let handler = handler_for(&factory);
        handler.check_digital_asset_link_relationship_for_web_apk(
            &testing_origin(),
            "https://example2.com/manifest.json",
            recording_callback(&results),
        );
        add_response(&factory, STATEMENT_LIST);
        assert_eq!(*results.borrow(), [RelationshipCheckResult::Success]);
    }

    #[test]
    fn web_apk_negative_response() {
        let factory = Rc::new(FakeFactory::default());
        let results = new_results();
        let handler = handler_for(&factory);
        handler.check_digital_asset_link_relationship_for_web_apk(
            &testing_origin(),
            "https://notverified.com/manifest.json",
            recording_callback(&results),
        );
        add_response(&factory, STATEMENT_LIST);
        assert_eq!(*results.borrow(), [RelationshipCheckResult::Failure]);
    }

    #[test]
    fn positive_response_multiple_fingerprints() {
        let factory = Rc::new(FakeFactory::default());
        let results = new_results();
        let handler = handler_for(&factory);
        let valid_fingerprints = vec![
            MULTIPLE_FINGERPRINT_1.to_string(),
            MULTIPLE_FINGERPRINT_2.to_string(),
        ];
        handler.check_digital_asset_link_relationship_for_android_app(
            &multiple_fingerprints_origin(),
            "multiple_fingerprints",
            valid_fingerprints,
            "com.example.muliple_fingerprints",
            recording_callback(&results),
        );
        add_response(&factory, STATEMENT_LIST);
        assert_eq!(*results.borrow(), [RelationshipCheckResult::Success]);
    }

    #[test]
    fn negative_response_missing_one_fingerprint() {
        let factory = Rc::new(FakeFactory::default());
        let results = new_results();
        let handler = handler_for(&factory);
        let valid_fingerprints = vec![
            MULTIPLE_FINGERPRINT_1.to_string(),
            // Missing in statement list.
            "FA:2A:03:CB:38:9C:F3:BE:28:E3:CA:7F:DA:2E:FA:4F:4A:96:F3:BC:45:2C:08:A2:16:A1:5D:FD:AB:46:AA:AA"
                .to_string(),
        ];
        handler.check_digital_asset_link_relationship_for_android_app(
            &multiple_fingerprints_origin(),
            "multiple_fingerprints",
            valid_fingerprints,
            "com.example.muliple_fingerprints",
            recording_callback(&results),
        );
        add_response(&factory, STATEMENT_LIST);
        assert_eq!(*results.borrow(), [RelationshipCheckResult::Failure]);
    }
}
