// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/web_url_request_util.h`, with the
//! definitions of `third_party/blink/renderer/platform/loader/web_url_request_util.cc`,
//! which no other crate has.
//!
//! The `WebString` of the request is a generic type here, since
//! `third-party-blink-s2` hides it behind [`ResourceRequest`]. The functions
//! need its text: [`WebStringText`] is the text that they read and write. The
//! request body of the request is a [`WebHttpBody`].
//!
//! The mojo calls that the C++ makes on remotes are the traits of
//! [`crate::web_http_body`]. Where the C++ wraps a pending remote in a
//! `mojo::Remote`, the caller gives the wrapping as a function, because the
//! body needs a clonable handle and the caller owns the remote.

use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::OnceLock;

use chromium_base::task::TaskQueue;
use chromium_base::token::Random;
use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter;
use chromium_mojom::services::network::public::mojom::fetch_api::RequestDestination;
use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_request::RequestContextType;
use services_network_s1::data_element::DataElement;
use services_network_s1::resource_request_body::ResourceRequestBody;
use third_party_blink_s2::web_url_request::{
    ResourceRequest, WebHttpHeaderVisitor, WebStringOps, WebUrlRequest,
};
use third_party_blink_s5::mixed_content::{context_type_from_request_context, CheckModeForPlugin};

pub use crate::web_http_body::{
    BlobRemote, DataPipeGetterRemote, HttpBodyElement, HttpBodyElementType, WebHttpBody,
};

/// The text operations of a `blink::WebString` that this file uses.
pub trait WebStringText: WebStringOps + Sized {
    /// Makes a `WebString` from text.
    fn from_text(text: &str) -> Self;

    /// The text of the `WebString`.
    fn to_text(&self) -> String;
}

/// `HeaderFlattener`: writes the headers of a request as `name: value` lines,
/// joined by CR LF, and leaves out the referrer.
struct HeaderFlattener {
    buffer: String,
}

impl<S: WebStringText> WebHttpHeaderVisitor<S> for HeaderFlattener {
    fn visit_header(&mut self, name: &S, value: &S) {
        // Skip over referrer headers found in the header map because we already
        // pulled it out as a separate parameter.
        if name.equals_ignoring_ascii_case("referer") {
            return;
        }
        if !self.buffer.is_empty() {
            self.buffer.push_str("\r\n");
        }
        self.buffer.push_str(&name.to_text());
        self.buffer.push_str(": ");
        self.buffer.push_str(&value.to_text());
    }
}

/// `GetWebURLRequestHeadersAsString`.
pub fn get_web_url_request_headers_as_string<R>(request: &WebUrlRequest<'_, R>) -> R::WebString
where
    R: ResourceRequest,
    R::WebString: WebStringText,
{
    let mut flattener = HeaderFlattener {
        buffer: String::new(),
    };
    request.visit_http_header_fields(&mut flattener);
    R::WebString::from_text(&flattener.buffer)
}

/// `GetWebHTTPBodyForRequestBody`.
///
/// A byte element is copied. A file element gets `-1` as its length when the
/// length is `uint64_t` maximum, and no modification time when the file has a
/// null one. A data pipe element is cloned, and `wrap_data_pipe` gives the
/// handle that the body keeps for the pending remote. A chunked data pipe is
/// not allowed here, and the C++ `NOTREACHED` ends the process; so does this.
/// An element that is not set (the `std::monostate` of the C++ variant) matches
/// no case of the C++ switch, and nothing is appended for it.
///
/// A data pipe element whose getter was released gives no pending remote, and
/// nothing is appended for it.
///
/// # Panics
///
/// Panics on a chunked data pipe element.
pub fn get_web_http_body_for_request_body(
    input: &ResourceRequestBody,
    queue: &TaskQueue,
    wrap_data_pipe: &dyn Fn(PendingRemote<dyn DataPipeGetter>) -> Rc<dyn DataPipeGetterRemote>,
) -> WebHttpBody {
    let mut http_body = WebHttpBody::new();
    http_body.initialize();
    http_body.set_identifier(input.identifier());
    http_body.set_contains_password_data(input.contains_sensitive_info());

    for element in input.elements() {
        match element {
            DataElement::Bytes(bytes) => http_body.append_data(bytes.bytes()),
            DataElement::File(file) => {
                let expected_modification_time = file.expected_modification_time();
                let modification_time = if expected_modification_time.is_null() {
                    None
                } else {
                    Some(expected_modification_time)
                };
                let length = file.length();
                let file_length = if length != u64::MAX {
                    length as i64
                } else {
                    -1
                };
                http_body.append_file_range(
                    &file.path().to_string_lossy(),
                    file.offset() as i64,
                    file_length,
                    modification_time,
                );
            }
            DataElement::DataPipe(data_pipe) => {
                if let Some(getter) = data_pipe.clone_data_pipe_getter(queue) {
                    http_body.append_data_pipe(wrap_data_pipe(getter));
                }
            }
            DataElement::ChunkedDataPipe(_) => {
                panic!("a chunked data pipe is not a body element of WebHTTPBody");
            }
            DataElement::Invalid => {}
        }
    }
    http_body
}

/// `GetRequestBodyForWebHTTPBody`: the network request body of `http_body`.
///
/// A blob element gives its data pipe getter, and a data pipe element gives a
/// clone of its getter. The body keeps its own getter in both cases.
pub fn get_request_body_for_web_http_body(http_body: &WebHttpBody) -> Rc<ResourceRequestBody> {
    let mut request_body = ResourceRequestBody::default();
    let mut index = 0;
    while let Some(element) = http_body.element_at(index) {
        index += 1;
        match element.element_type {
            HttpBodyElementType::Data => request_body.append_bytes(element.data),
            HttpBodyElementType::File => {
                let path = std::path::PathBuf::from(&element.file_path);
                let modification_time = element
                    .modification_time
                    .unwrap_or_else(chromium_base::time::Time::default);
                if element.file_length == -1 {
                    request_body.append_file_range(path, 0, u64::MAX, modification_time);
                } else {
                    request_body.append_file_range(
                        path,
                        element.file_start as u64,
                        element.file_length as u64,
                        modification_time,
                    );
                }
            }
            HttpBodyElementType::Blob => {
                if let Some(blob) = &element.blob {
                    request_body.append_data_pipe(blob.as_data_pipe_getter());
                }
            }
            HttpBodyElementType::DataPipe => {
                if let Some(getter) = &element.data_pipe_getter {
                    request_body.append_data_pipe(getter.clone_getter());
                }
            }
        }
    }
    request_body.set_identifier(http_body.identifier());
    request_body.set_contains_sensitive_info(http_body.contains_password_data());
    Rc::new(request_body)
}

/// `GetRequestBodyForWebURLRequest`: the network request body of `request`,
/// `None` for a null body.
///
/// The C++ `DCHECK` that a `GET` or `HEAD` request has no body compares the
/// method without regard to ASCII case, since [`WebStringOps`] has no exact
/// comparison. It is a `debug_assert!`.
pub fn get_request_body_for_web_url_request<R>(
    request: &WebUrlRequest<'_, R>,
) -> Option<Rc<ResourceRequestBody>>
where
    R: ResourceRequest<HttpBody = WebHttpBody>,
    R::WebString: WebStringText,
{
    let http_body = request.http_body();
    if http_body.is_null() {
        return None;
    }
    let method = request.http_method();
    debug_assert!(
        !method.equals_ignoring_ascii_case("GET") && !method.equals_ignoring_ascii_case("HEAD"),
        "GET and HEAD requests shouldn't have http bodies"
    );
    Some(get_request_body_for_web_http_body(&http_body))
}

/// `GetRequestContextTypeForWebURLRequest`.
pub fn get_request_context_type_for_web_url_request<R: ResourceRequest>(
    request: &WebUrlRequest<'_, R>,
) -> RequestContextType {
    request.get_request_context()
}

/// `GetRequestDestinationForWebURLRequest`.
pub fn get_request_destination_for_web_url_request<R: ResourceRequest>(
    request: &WebUrlRequest<'_, R>,
) -> RequestDestination {
    request.get_request_destination()
}

/// `GetMixedContentContextTypeForWebURLRequest`.
pub fn get_mixed_content_context_type_for_web_url_request<R: ResourceRequest>(
    request: &WebUrlRequest<'_, R>,
) -> third_party_blink_s5::mixed_content::MixedContentContextType {
    context_type_from_request_context(request.get_request_context(), CheckModeForPlugin::Lax)
}

/// `GenerateRequestId`.
///
/// The first id of the process is a random number from 0 to 2^20, which the
/// caller's `random` gives the first time. Each call then adds the next value
/// of a sequence that starts at 0. The sum wraps around in `i32`.
pub fn generate_request_id(random: &dyn Random) -> i32 {
    static INITIAL_REQUEST_ID: OnceLock<i32> = OnceLock::new();
    static SEQUENCE: AtomicI32 = AtomicI32::new(0);
    let initial = *INITIAL_REQUEST_ID.get_or_init(|| random.int_in(0, 1 << 20));
    initial.wrapping_add(SEQUENCE.fetch_add(1, Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use std::path::{Path, PathBuf};

    /// A `WebString` of the tests: the text itself.
    #[derive(Clone, Debug, PartialEq)]
    struct Text(String);

    impl WebStringOps for Text {
        fn equals_ignoring_ascii_case(&self, other: &str) -> bool {
            self.0.eq_ignore_ascii_case(other)
        }
    }

    impl WebStringText for Text {
        fn from_text(text: &str) -> Self {
            Text(text.to_string())
        }

        fn to_text(&self) -> String {
            self.0.clone()
        }
    }

    /// A random source with a fixed value.
    struct FixedRandom(u64);

    impl Random for FixedRandom {
        fn next_u64(&self) -> u64 {
            self.0
        }
    }

    fn no_data_pipes(_: PendingRemote<dyn DataPipeGetter>) -> Rc<dyn DataPipeGetterRemote> {
        unreachable!("the test bodies have no data pipe element")
    }

    #[test]
    fn header_flattener_skips_referer_and_joins_with_crlf() {
        let mut flattener = HeaderFlattener {
            buffer: String::new(),
        };
        let visit = |flattener: &mut HeaderFlattener, name: &str, value: &str| {
            WebHttpHeaderVisitor::<Text>::visit_header(
                flattener,
                &Text(name.to_string()),
                &Text(value.to_string()),
            );
        };
        visit(&mut flattener, "Accept", "text/html");
        visit(&mut flattener, "REFERER", "https://example.test/");
        visit(&mut flattener, "X-Test", "1");
        assert_eq!(flattener.buffer, "Accept: text/html\r\nX-Test: 1");
    }

    #[test]
    fn header_flattener_of_no_headers_is_empty() {
        let flattener = HeaderFlattener {
            buffer: String::new(),
        };
        assert_eq!(Text::from_text(&flattener.buffer), Text(String::new()));
    }

    #[test]
    fn body_copies_bytes_identifier_and_password_flag() {
        let mut body = ResourceRequestBody::default();
        body.set_identifier(7);
        body.set_contains_sensitive_info(true);
        body.append_bytes(b"abc".to_vec());

        let http_body =
            get_web_http_body_for_request_body(&body, &TaskQueue::default(), &no_data_pipes);
        assert!(!http_body.is_null());
        assert_eq!(http_body.identifier(), 7);
        assert!(http_body.contains_password_data());
        let element = http_body.element_at(0).expect("one element");
        assert_eq!(element.element_type, HttpBodyElementType::Data);
        assert_eq!(element.data, b"abc");
        assert!(http_body.element_at(1).is_none());
    }

    #[test]
    fn file_of_maximum_length_and_null_time_is_minus_one_and_none() {
        let mut body = ResourceRequestBody::default();
        body.append_file_range(PathBuf::from("/tmp/x"), 10, u64::MAX, Time::default());

        let http_body =
            get_web_http_body_for_request_body(&body, &TaskQueue::default(), &no_data_pipes);
        let element = http_body.element_at(0).expect("one element");
        assert_eq!(element.element_type, HttpBodyElementType::File);
        assert_eq!(element.file_path, "/tmp/x");
        assert_eq!(element.file_start, 10);
        assert_eq!(element.file_length, -1);
        assert_eq!(element.modification_time, None);
    }

    #[test]
    fn file_with_length_and_time_keeps_both() {
        let mut body = ResourceRequestBody::default();
        let time = Time::from_time_t(1_000);
        body.append_file_range(PathBuf::from("/tmp/y"), 0, 5, time);

        let http_body =
            get_web_http_body_for_request_body(&body, &TaskQueue::default(), &no_data_pipes);
        let element = http_body.element_at(0).expect("one element");
        assert_eq!(element.file_length, 5);
        assert_eq!(element.modification_time, Some(time));
    }

    #[test]
    fn http_body_round_trips_to_request_body() {
        let mut http_body = WebHttpBody::new();
        http_body.initialize();
        http_body.set_identifier(3);
        http_body.set_contains_password_data(true);
        http_body.append_data(b"xyz");
        http_body.append_file_range("/tmp/x", 2, 4, None);
        http_body.append_file_range("/tmp/z", 0, -1, None);

        let request = get_request_body_for_web_http_body(&http_body);
        assert_eq!(request.identifier(), 3);
        assert!(request.contains_sensitive_info());
        let elements = request.elements();
        assert_eq!(elements.len(), 3);
        match &elements[0] {
            DataElement::Bytes(bytes) => assert_eq!(bytes.bytes(), b"xyz"),
            other => panic!("expected bytes, got {other:?}"),
        }
        match &elements[1] {
            DataElement::File(file) => {
                assert_eq!(file.path(), Path::new("/tmp/x"));
                assert_eq!(file.offset(), 2);
                assert_eq!(file.length(), 4);
                assert!(file.expected_modification_time().is_null());
            }
            other => panic!("expected a file, got {other:?}"),
        }
        match &elements[2] {
            DataElement::File(file) => assert_eq!(file.length(), u64::MAX),
            other => panic!("expected a file, got {other:?}"),
        }
    }

    #[test]
    fn null_http_body_gives_empty_request_body() {
        let request = get_request_body_for_web_http_body(&WebHttpBody::new());
        assert!(request.elements().is_empty());
        assert_eq!(request.identifier(), 0);
        assert!(!request.contains_sensitive_info());
    }

    #[test]
    #[should_panic(expected = "the body must be initialized")]
    fn setting_identifier_of_null_body_panics() {
        WebHttpBody::new().set_identifier(1);
    }

    #[test]
    fn request_ids_count_up_from_the_first_one() {
        let random = FixedRandom(0);
        let first = generate_request_id(&random);
        let second = generate_request_id(&random);
        assert!((0..=1 << 20).contains(&first));
        assert_eq!(second, first.wrapping_add(1));
    }
}
