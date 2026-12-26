// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/request_data_wrapper.h` and
//! `.cc`.
//!
//! `TachyonResponse` is declared in a header that is not in this crate, so the
//! response type is a parameter `R` of [`RequestDataWrapper`].

use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;

/// The content type of a request, unless the caller gives another one.
pub const DEFAULT_CONTENT_TYPE: &str = "application/x-protobuf";

/// `RequestDataWrapper`: the data of one Tachyon request, and the callback that
/// receives its response.
pub struct RequestDataWrapper<R> {
    /// The traffic annotation of the request.
    pub annotation_tag: NetworkTrafficAnnotationTag,
    /// The URL of the request. The C++ `string_view` is copied here.
    pub url: String,
    /// The number of times that the request may be retried.
    pub max_retries: i32,
    /// Receives the response. It is called once.
    pub response_cb: Box<dyn FnOnce(R)>,
    /// The OAuth version used by the request.
    pub oauth_version: i32,
    /// The number of OAuth retries done so far.
    pub oauth_retry_num: i32,
    /// The serialized request body. It is binary protobuf data.
    pub content_data: Vec<u8>,
    /// The content type of the body.
    pub content_type: String,
    /// The name of the UMA histogram that records the request, if any.
    pub uma_name: Option<String>,
}

impl<R> RequestDataWrapper<R> {
    /// `RequestDataWrapper(annotation_tag, url, max_retries, response_cb)`, with
    /// the default content type.
    pub fn new(
        annotation_tag: NetworkTrafficAnnotationTag,
        url: &str,
        max_retries: i32,
        response_cb: Box<dyn FnOnce(R)>,
    ) -> Self {
        Self::with_content_type(
            annotation_tag,
            url,
            max_retries,
            response_cb,
            DEFAULT_CONTENT_TYPE,
        )
    }

    /// `RequestDataWrapper` with the `content_type_param` argument.
    pub fn with_content_type(
        annotation_tag: NetworkTrafficAnnotationTag,
        url: &str,
        max_retries: i32,
        response_cb: Box<dyn FnOnce(R)>,
        content_type: &str,
    ) -> Self {
        Self {
            annotation_tag,
            url: url.to_string(),
            max_retries,
            response_cb,
            oauth_version: 0,
            oauth_retry_num: 0,
            content_data: Vec::new(),
            content_type: content_type.to_string(),
            uma_name: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag() -> NetworkTrafficAnnotationTag {
        NetworkTrafficAnnotationTag {
            unique_id_hash_code: 42,
        }
    }

    #[test]
    fn default_values_match_the_cpp_constructor() {
        let wrapper: RequestDataWrapper<u32> =
            RequestDataWrapper::new(tag(), "https://example.test/", 3, Box::new(|_| {}));
        assert_eq!(wrapper.url, "https://example.test/");
        assert_eq!(wrapper.max_retries, 3);
        assert_eq!(wrapper.content_type, "application/x-protobuf");
        assert_eq!(wrapper.oauth_version, 0);
        assert_eq!(wrapper.oauth_retry_num, 0);
        assert!(wrapper.content_data.is_empty());
        assert!(wrapper.uma_name.is_none());
    }

    #[test]
    fn content_type_argument_is_kept() {
        let wrapper: RequestDataWrapper<u32> = RequestDataWrapper::with_content_type(
            tag(),
            "https://example.test/",
            0,
            Box::new(|_| {}),
            "application/json",
        );
        assert_eq!(wrapper.content_type, "application/json");
    }
}
