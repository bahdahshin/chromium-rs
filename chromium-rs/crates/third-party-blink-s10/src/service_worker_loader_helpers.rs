// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/service_worker/service_worker_loader_helpers.h`
//! and `third_party/blink/common/service_worker/service_worker_loader_helpers.cc`.
//!
//! The C++ class `ServiceWorkerLoaderHelpers` has only static functions, so
//! they are free functions here. `ComputeRedirectInfo` is not in this module
//! (see the crate documentation).
//!
//! The data pipe and the blob are not in any crate, so
//! [`read_blob_response_body`] takes them through the trait [`BlobReader`].

use std::sync::Arc;

use chromium_mojom::services::network::public::mojom::fetch_api::{
    FetchResponseSource, FetchResponseType, RequestDestination,
};
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_response::FetchAPIResponse;
use net_base_s2::net_error_list::ERR_FAILED;
use net_http_s1::http_response_headers::{Builder, HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_version::HttpVersion;
use services_network_s4::request_destination::IsRequestDestinationEmbeddedFrame;
use services_network_s4::unencoded_digests::ParseUnencodedDigestsFromHeaders;

/// `network::cors::IsCorsSafelistedResponseHeaderName`: the names of the Fetch
/// standard's safelist, compared without regard to ASCII case.
fn is_cors_safelisted_response_header_name(name: &str) -> bool {
    const SAFELISTED: [&str; 7] = [
        "cache-control",
        "content-language",
        "content-length",
        "content-type",
        "expires",
        "last-modified",
        "pragma",
    ];
    SAFELISTED
        .iter()
        .any(|safe| name.eq_ignore_ascii_case(safe))
}

/// `IsCorsExposedResponseHeader`: whether a response header stays visible in a
/// CORS filtered response.
fn is_cors_exposed_response_header(name: &str, cors_exposed_header_names: &[String]) -> bool {
    if is_cors_safelisted_response_header_name(name) {
        return true;
    }
    // "content-range" is not a standard CORS-safelisted response header, but it
    // is required by C++ media loaders (e.g. WebMediaPlayer) to process "206
    // Partial Content" range responses. We permit it in URLResponseHead to avoid
    // breaking media playback, while it remains filtered out and hidden from
    // JavaScript's view in the renderer.
    if name.eq_ignore_ascii_case("content-range") {
        return true;
    }
    // SRI HTTP message signature and digest headers are required by C++ loaders
    // and Blink integrity verification to validate message signatures on CORS
    // responses intercepted by Service Workers.
    if name.eq_ignore_ascii_case("signature")
        || name.eq_ignore_ascii_case("signature-input")
        || name.eq_ignore_ascii_case("unencoded-digest")
    {
        return true;
    }
    cors_exposed_header_names
        .iter()
        .any(|exposed| name.eq_ignore_ascii_case(exposed))
}

/// `ServiceWorkerLoaderHelpers::IsMainRequestDestination`.
pub fn is_main_request_destination(destination: RequestDestination) -> bool {
    // `blink::IsRequestDestinationFrame`: kObject and kEmbed can also be
    // destinations for a frame navigation.
    let is_frame = destination == RequestDestination::kDocument
        || destination == RequestDestination::kObject
        || destination == RequestDestination::kEmbed
        || IsRequestDestinationEmbeddedFrame(destination);
    // A dedicated worker or shared worker script is considered to be a main
    // resource.
    is_frame
        || destination == RequestDestination::kWorker
        || destination == RequestDestination::kSharedWorker
}

/// `ServiceWorkerLoaderHelpers::FetchResponseSourceToSuffix`. The strings are
/// used for recording UMAs, so they do not change.
pub fn fetch_response_source_to_suffix(source: FetchResponseSource) -> &'static str {
    match source {
        FetchResponseSource::kUnspecified => "Unspecified",
        FetchResponseSource::kNetwork => "Network",
        FetchResponseSource::kHttpCache => "HttpCache",
        FetchResponseSource::kCacheStorage => "CacheStorage",
    }
}

/// `ServiceWorkerLoaderHelpers::GetHttpResponseHeaders`: the headers of a
/// fetch response as one header block. In a CORS filtered response only the
/// exposed headers are kept.
///
/// The status line is the status code, a space and the status text. The
/// headers are added in the order of the map, as in the C++.
pub fn get_http_response_headers(response: &FetchAPIResponse) -> Arc<HttpResponseHeaders> {
    let status = format!("{} {}", response.status_code, response.status_text);
    let mut builder = Builder::new(HttpVersion::new(1, 1), status.as_bytes());
    // `response.headers` holds the header list of the internal response. For a
    // CORS filtered response, restrict the resulting header list to the
    // CORS-safelisted response headers and any explicitly exposed names.
    // https://fetch.spec.whatwg.org/#concept-filtered-response-cors
    let is_cors_filtered = response.response_type == FetchResponseType::kCors;
    for (name, value) in &response.headers {
        if is_cors_filtered
            && !is_cors_exposed_response_header(name, &response.cors_exposed_header_names)
        {
            continue;
        }
        builder.add_header(name.as_bytes(), value.as_bytes());
    }
    builder.build()
}

/// `ServiceWorkerLoaderHelpers::SaveResponseInfo`: copies the fields of a fetch
/// response into the response head of the loader.
pub fn save_response_info(
    deps: &dyn ResponseHeadersDeps,
    response: &FetchAPIResponse,
    out_head: &mut URLResponseHead,
) {
    out_head.was_fetched_via_service_worker = true;
    out_head.url_list_via_service_worker = response.url_list.clone();
    out_head.response_type = response.response_type;
    out_head.padding = response.padding;
    if let Some(mime_type) = &response.mime_type {
        // The mime type set on |response| may have a charset included. The
        // loading stack, however, expects the charset to already have been
        // stripped. Parse out the mime type essence without any charset and
        // store the result on |out_head|.
        let mut mime = Vec::new();
        let mut charset = Vec::new();
        let mut had_charset = false;
        deps.parse_content_type(
            mime_type.as_bytes(),
            &mut mime,
            &mut charset,
            &mut had_charset,
        );
        out_head.mime_type = String::from_utf8_lossy(&mime).into_owned();
    }
    out_head.response_time = response.response_time;
    out_head.service_worker_response_source = response.response_source;
    out_head.cache_storage_cache_name = response
        .cache_storage_cache_name
        .clone()
        .unwrap_or_default();
    out_head.cors_exposed_header_names = response.cors_exposed_header_names.clone();
    out_head.did_service_worker_navigation_preload = false;
    out_head.parsed_headers = response.parsed_headers.clone();
    out_head.connection_info = response.connection_info;
    out_head.alpn_negotiated_protocol = response.alpn_negotiated_protocol.clone();
    out_head.was_fetched_via_spdy = response.was_fetched_via_spdy;
    out_head.has_range_requested = response.has_range_requested;
    out_head.request_include_credentials = response.request_include_credentials;
    out_head.auth_challenge_info = response.auth_challenge_info.clone();
    out_head.timing_allow_passed = false;
    save_response_headers(deps, response, out_head);
}

/// `SaveResponseHeaders`, the static function of the .cc file that fills in
/// the header fields of the response head.
fn save_response_headers(
    deps: &dyn ResponseHeadersDeps,
    response: &FetchAPIResponse,
    out_head: &mut URLResponseHead,
) {
    let headers = get_http_response_headers(response);
    out_head.headers = Some(MojomHttpResponseHeaders {
        headers: headers.serialize_for_mojo_ipc(),
    });

    // Populate |out_head|'s MIME type with the value from the HTTP response
    // headers.
    if out_head.mime_type.is_empty() {
        if let Some(mime_type) = headers.get_mime_type(deps) {
            out_head.mime_type = String::from_utf8_lossy(&mime_type).into_owned();
        }
    }

    // Populate |out_head|'s charset with the value from the HTTP response
    // headers.
    if out_head.charset.is_empty() {
        if let Some(charset) = headers.get_charset(deps) {
            out_head.charset = String::from_utf8_lossy(&charset).into_owned();
        }
    }

    // Populate |out_head|'s content length with the value from the HTTP response
    // headers.
    if out_head.content_length == -1 {
        out_head.content_length = match headers.get_content_length() {
            Some(length) => i64::try_from(length).unwrap_or(-1),
            None => -1,
        };
    }

    // Populate |out_head|'s encoded data length by checking the response source.
    // If the response is not from network, we store 0 since no data is
    // transferred over network.
    if out_head.encoded_data_length == -1 {
        if response.response_source == FetchResponseSource::kNetwork {
            out_head.encoded_data_length = match headers.get_content_length() {
                Some(length) => i64::try_from(length).unwrap_or(-1),
                None => -1,
            };
        } else {
            out_head.encoded_data_length = 0;
        }
    }

    out_head.unencoded_digests = Some(ParseUnencodedDigestsFromHeaders(&headers));
}

/// What [`read_blob_response_body`] needs from the blob and the data pipe.
pub trait BlobReader {
    /// The consumer end of the data pipe that the body is read from.
    type Consumer;

    /// `BlobUtils::GetDataPipeCapacity(blob_size)`: the capacity of the data
    /// pipe for a blob of `blob_size` bytes.
    fn data_pipe_capacity(&self, blob_size: u64) -> u32;

    /// Creates a data pipe of `capacity` bytes and calls `ReadAll` on the blob
    /// with its producer end and with `client`. Returns the consumer end, or
    /// `None` if the data pipe could not be created. In that case `ReadAll` is
    /// not called.
    fn read_all(&mut self, capacity: u32, client: BlobCompleteCaller) -> Option<Self::Consumer>;
}

/// `BlobCompleteCaller`: the `BlobReaderClient` that calls back when the
/// reading of the blob is complete.
pub struct BlobCompleteCaller {
    on_complete: Option<Box<dyn FnOnce(i32)>>,
}

impl BlobCompleteCaller {
    /// Makes a client that calls `on_complete` with the net error once.
    pub fn new(on_complete: Box<dyn FnOnce(i32)>) -> Self {
        Self {
            on_complete: Some(on_complete),
        }
    }

    /// `OnCalculatedSize`: nothing to do.
    pub fn on_calculated_size(&self, _total_size: u64, _expected_content_size: u64) {}

    /// `OnComplete`: calls the callback with `status`. The data length is not
    /// used.
    pub fn on_complete(mut self, status: i32, _data_length: u64) {
        if let Some(callback) = self.on_complete.take() {
            callback(status);
        }
    }
}

/// `ServiceWorkerLoaderHelpers::ReadBlobResponseBody`. Returns the consumer end
/// of the data pipe, or the net error that the C++ returns (`net::ERR_FAILED`)
/// when the data pipe cannot be created.
pub fn read_blob_response_body<B: BlobReader>(
    blob: &mut B,
    blob_size: u64,
    on_blob_read_complete: Box<dyn FnOnce(i32)>,
) -> Result<B::Consumer, i32> {
    let capacity = blob.data_pipe_capacity(blob_size);
    let client = BlobCompleteCaller::new(on_blob_read_complete);
    blob.read_all(capacity, client).ok_or(ERR_FAILED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_http_s1::http_status_code::HttpStatusCode;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The deps of the response headers for these tests. A `Content-Type` is
    /// split at the `;`, and a `charset=` parameter sets the charset. The
    /// times and the feature are not used by these tests.
    struct TestDeps;

    impl ResponseHeadersDeps for TestDeps {
        fn time_from_utc_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
            None
        }

        fn time_from_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
            None
        }

        fn parse_content_type(
            &self,
            value: &[u8],
            mime_type: &mut Vec<u8>,
            charset: &mut Vec<u8>,
            had_charset: &mut bool,
        ) {
            let mut parts = value.split(|&b| b == b';');
            let essence = parts.next().unwrap_or_default();
            mime_type.clear();
            mime_type.extend(essence.iter().map(u8::to_ascii_lowercase));
            for parameter in parts {
                let parameter = parameter.trim_ascii();
                if parameter.len() >= 8 && parameter[..8].eq_ignore_ascii_case(b"charset=") {
                    charset.clear();
                    charset.extend_from_slice(&parameter[8..]);
                    *had_charset = true;
                }
            }
        }

        fn cache_control_immutable_enabled(&self) -> bool {
            false
        }

        fn record_enumeration(
            &self,
            _histogram: &str,
            _sample: HttpStatusCode,
            _boundary: HttpStatusCode,
        ) {
        }
    }

    /// The header block of `head`, read back as the headers of the response.
    fn headers_of(head: &URLResponseHead) -> HttpResponseHeaders {
        let raw = match &head.headers {
            Some(headers) => headers.headers.clone(),
            None => Vec::new(),
        };
        HttpResponseHeaders::new(&TestDeps, &raw)
    }

    fn response_with_status(status_code: u16, status_text: &str) -> FetchAPIResponse {
        FetchAPIResponse {
            status_code,
            status_text: status_text.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn get_http_response_headers_keeps_every_header() {
        let mut response = response_with_status(200, "OK");
        response
            .headers
            .insert("Content-Type".into(), "text/html".into());
        response
            .headers
            .insert("X-Custom-Header".into(), "CustomValue".into());

        let headers = get_http_response_headers(&response);

        assert_eq!(200, headers.response_code());
        assert_eq!(b"OK".to_vec(), headers.get_status_text());
        assert_eq!(
            Some(b"text/html".to_vec()),
            headers.get_normalized_header(b"Content-Type")
        );
        assert_eq!(
            Some(b"CustomValue".to_vec()),
            headers.get_normalized_header(b"X-Custom-Header")
        );
    }

    #[test]
    fn get_http_response_headers_without_headers() {
        let response = response_with_status(404, "Not Found");

        let headers = get_http_response_headers(&response);

        assert_eq!(404, headers.response_code());
        assert_eq!(b"Not Found".to_vec(), headers.get_status_text());
    }

    #[test]
    fn get_http_response_headers_cors_filtered() {
        let mut response = response_with_status(200, "OK");
        response.response_type = FetchResponseType::kCors;
        response
            .headers
            .insert("Content-Type".into(), "text/html".into());
        response
            .headers
            .insert("Cache-Control".into(), "no-store".into());
        response
            .headers
            .insert("Server-Timing".into(), "metric;desc=value".into());
        response
            .headers
            .insert("Link".into(), "</a>; rel=preload".into());
        response.headers.insert("X-Exposed".into(), "ok".into());
        response.headers.insert("X-Hidden".into(), "no".into());
        response.cors_exposed_header_names = vec!["x-exposed".to_string()];

        let headers = get_http_response_headers(&response);

        assert_eq!(200, headers.response_code());
        assert_eq!(
            Some(b"text/html".to_vec()),
            headers.get_normalized_header(b"Content-Type")
        );
        assert_eq!(
            Some(b"no-store".to_vec()),
            headers.get_normalized_header(b"Cache-Control")
        );
        assert_eq!(
            Some(b"ok".to_vec()),
            headers.get_normalized_header(b"X-Exposed")
        );
        assert!(!headers.has_header(b"Server-Timing"));
        assert!(!headers.has_header(b"Link"));
        assert!(!headers.has_header(b"X-Hidden"));
    }

    #[test]
    fn get_http_response_headers_cors_without_exposed_names() {
        let mut response = response_with_status(200, "OK");
        response.response_type = FetchResponseType::kCors;
        response
            .headers
            .insert("Content-Length".into(), "10".into());
        response
            .headers
            .insert("Content-Range".into(), "bytes 0-9/10".into());
        response
            .headers
            .insert("Server-Timing".into(), "metric;desc=value".into());

        let headers = get_http_response_headers(&response);

        assert_eq!(
            Some(b"10".to_vec()),
            headers.get_normalized_header(b"Content-Length")
        );
        assert_eq!(
            Some(b"bytes 0-9/10".to_vec()),
            headers.get_normalized_header(b"Content-Range")
        );
        assert!(!headers.has_header(b"Server-Timing"));
    }

    #[test]
    fn save_response_info_cors_filtered() {
        let mut response = response_with_status(200, "OK");
        response.response_type = FetchResponseType::kCors;
        response
            .headers
            .insert("Content-Type".into(), "text/html".into());
        response
            .headers
            .insert("Server-Timing".into(), "metric;desc=value".into());
        response.cors_exposed_header_names = vec!["X-Exposed".to_string()];
        let mut head = URLResponseHead::default();

        save_response_info(&TestDeps, &response, &mut head);

        assert!(head.headers.is_some());
        let headers = headers_of(&head);
        assert_eq!(
            Some(b"text/html".to_vec()),
            headers.get_normalized_header(b"Content-Type")
        );
        assert!(!headers.has_header(b"Server-Timing"));
        assert_eq!(FetchResponseType::kCors, head.response_type);
    }

    #[test]
    fn save_response_info_basic_is_not_filtered() {
        let mut response = response_with_status(200, "OK");
        response.response_type = FetchResponseType::kBasic;
        response
            .headers
            .insert("Content-Type".into(), "text/html".into());
        response
            .headers
            .insert("Server-Timing".into(), "metric;desc=value".into());
        let mut head = URLResponseHead::default();

        save_response_info(&TestDeps, &response, &mut head);

        assert!(head.headers.is_some());
        let headers = headers_of(&head);
        assert_eq!(
            Some(b"text/html".to_vec()),
            headers.get_normalized_header(b"Content-Type")
        );
        assert_eq!(
            Some(b"metric;desc=value".to_vec()),
            headers.get_normalized_header(b"Server-Timing")
        );
    }

    #[test]
    fn save_response_info_resets_timing_allow_passed() {
        let mut response = response_with_status(200, "OK");
        response.response_type = FetchResponseType::kOpaque;
        let mut head = URLResponseHead {
            timing_allow_passed: true,
            ..Default::default()
        };

        save_response_info(&TestDeps, &response, &mut head);

        assert!(!head.timing_allow_passed);
    }

    #[test]
    fn save_response_info_parses_unencoded_digests() {
        let mut response = response_with_status(200, "OK");
        response.response_type = FetchResponseType::kBasic;
        response.headers.insert(
            "Unencoded-Digest".into(),
            "sha-256=:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=:".into(),
        );
        let mut head = URLResponseHead::default();

        save_response_info(&TestDeps, &response, &mut head);

        assert!(head.headers.is_some());
        let digests = head.unencoded_digests.as_ref();
        assert_eq!(Some(1), digests.map(|d| d.digests.len()));
    }

    #[test]
    fn save_response_info_cors_keeps_the_sri_headers() {
        let mut response = response_with_status(200, "OK");
        response.response_type = FetchResponseType::kCors;
        response.headers.insert(
            "Unencoded-Digest".into(),
            "sha-256=:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=:".into(),
        );
        response
            .headers
            .insert("Signature".into(), "sig=:AAAA==:".into());
        response.headers.insert(
            "Signature-Input".into(),
            "sig=(\"unencoded-digest\";sf)".into(),
        );
        // An unrelated header that is not safelisted is still stripped.
        response
            .headers
            .insert("X-Custom-Header".into(), "custom".into());
        let mut head = URLResponseHead::default();

        save_response_info(&TestDeps, &response, &mut head);

        assert!(head.headers.is_some());
        let headers = headers_of(&head);
        assert!(headers.has_header(b"Unencoded-Digest"));
        assert!(headers.has_header(b"Signature"));
        assert!(headers.has_header(b"Signature-Input"));
        assert!(!headers.has_header(b"X-Custom-Header"));
        let digests = head.unencoded_digests.as_ref();
        assert_eq!(Some(1), digests.map(|d| d.digests.len()));
    }

    #[test]
    fn save_response_info_copies_range_and_credentials() {
        let mut response = response_with_status(206, "Partial Content");
        response.response_type = FetchResponseType::kOpaque;
        response.has_range_requested = true;
        response.request_include_credentials = false;
        let mut head = URLResponseHead {
            has_range_requested: false,
            request_include_credentials: true,
            ..Default::default()
        };

        save_response_info(&TestDeps, &response, &mut head);
        assert!(head.has_range_requested);
        assert!(!head.request_include_credentials);

        response.has_range_requested = false;
        response.request_include_credentials = true;
        save_response_info(&TestDeps, &response, &mut head);
        assert!(!head.has_range_requested);
        assert!(head.request_include_credentials);
    }

    #[test]
    fn fetch_response_source_suffixes_are_the_uma_strings() {
        assert_eq!(
            "Unspecified",
            fetch_response_source_to_suffix(FetchResponseSource::kUnspecified)
        );
        assert_eq!(
            "Network",
            fetch_response_source_to_suffix(FetchResponseSource::kNetwork)
        );
        assert_eq!(
            "HttpCache",
            fetch_response_source_to_suffix(FetchResponseSource::kHttpCache)
        );
        assert_eq!(
            "CacheStorage",
            fetch_response_source_to_suffix(FetchResponseSource::kCacheStorage)
        );
    }

    #[test]
    fn main_request_destinations_include_workers_and_frames() {
        assert!(is_main_request_destination(RequestDestination::kDocument));
        assert!(is_main_request_destination(RequestDestination::kWorker));
        assert!(is_main_request_destination(
            RequestDestination::kSharedWorker
        ));
        assert!(!is_main_request_destination(RequestDestination::kEmpty));
    }

    /// A blob reader that records the capacity and keeps the client, so that
    /// the test can finish the read.
    #[derive(Default)]
    struct FakeBlob {
        requested_capacity: RefCell<Option<u32>>,
        client: RefCell<Option<BlobCompleteCaller>>,
        can_create_pipe: bool,
    }

    impl BlobReader for FakeBlob {
        type Consumer = u32;

        fn data_pipe_capacity(&self, blob_size: u64) -> u32 {
            u32::try_from(blob_size).unwrap_or(u32::MAX)
        }

        fn read_all(&mut self, capacity: u32, client: BlobCompleteCaller) -> Option<u32> {
            if !self.can_create_pipe {
                return None;
            }
            *self.requested_capacity.borrow_mut() = Some(capacity);
            *self.client.borrow_mut() = Some(client);
            Some(capacity)
        }
    }

    #[test]
    fn read_blob_response_body_reports_the_status_of_the_read() {
        let mut blob = FakeBlob {
            can_create_pipe: true,
            ..Default::default()
        };
        let completed = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&completed);

        let consumer = read_blob_response_body(
            &mut blob,
            16,
            Box::new(move |status| *sink.borrow_mut() = Some(status)),
        );

        assert_eq!(Ok(16), consumer);
        assert_eq!(Some(16), *blob.requested_capacity.borrow());
        assert_eq!(None, *completed.borrow());
        let client = blob.client.borrow_mut().take();
        if let Some(client) = client {
            client.on_complete(0, 16);
        }
        assert_eq!(Some(0), *completed.borrow());
    }

    #[test]
    fn read_blob_response_body_fails_without_a_data_pipe() {
        let mut blob = FakeBlob::default();
        let completed = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&completed);

        let consumer = read_blob_response_body(
            &mut blob,
            16,
            Box::new(move |status| *sink.borrow_mut() = Some(status)),
        );

        assert_eq!(Err(ERR_FAILED), consumer);
        assert_eq!(None, *blob.requested_capacity.borrow());
        assert_eq!(None, *completed.borrow());
    }
}
