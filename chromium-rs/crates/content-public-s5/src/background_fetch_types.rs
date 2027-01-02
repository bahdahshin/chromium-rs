// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/background_fetch/background_fetch_types.h` and
//! `background_fetch_types.cc`.
//!
//! The C++ copies a settled fetch's response and request, so that the Background
//! Fetch code can keep them. Only the fields that Background Fetch uses are
//! copied. The other fields must be unset, which is checked with `assert!`, as
//! the C++ does with `CHECK`.
//!
//! Differences from the C++:
//!
//! - A `scoped_refptr` body (`FetchAPIRequestBody`) is shared in C++. The
//!   generated Rust struct cannot be shared or copied, so the caller supplies
//!   the copy with the trait [`RequestBodyShare`].
//! - A mojo pipe is created with a [`TaskQueue`], which the C++ gets from the
//!   thread. The `Blob::Clone` call is made on that queue, as in C++.
//! - The C++ moves the blob's pending remote out of the original message while
//!   it clones it, and leaves a new pending remote in its place. The Rust
//!   functions take `&mut` to the original, and do the same.

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, Remote};
use chromium_mojom::third_party::blink::public::mojom::blob::blob::Blob;
use chromium_mojom::third_party::blink::public::mojom::blob::serialized_blob::SerializedBlob;
use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_request::{
    FetchAPIRequest, FetchAPIRequestBody,
};
use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_response::FetchAPIResponse;

/// The copy of the body of a request. In C++ this is a `scoped_refptr`, so the
/// copy shares the body. The caller decides how the body is shared.
pub trait RequestBodyShare {
    /// Returns a value that refers to the same body as `body`.
    fn share_body(&self, body: &FetchAPIRequestBody) -> FetchAPIRequestBody;
}

/// `BackgroundFetchSettledFetch`: copies of the responses and requests of a
/// settled fetch.
pub struct BackgroundFetchSettledFetch;

impl BackgroundFetchSettledFetch {
    /// `BackgroundFetchSettledFetch::CloneResponse`. Returns `None` when
    /// `response` is null.
    ///
    /// # Panics
    ///
    /// Panics when a field that Background Fetch does not copy is set in
    /// `response`, as the C++ `CHECK`s do.
    pub fn clone_response(
        response: &mut Option<FetchAPIResponse>,
        queue: &TaskQueue,
    ) -> Option<FetchAPIResponse> {
        // A null response gives a null copy.
        let original = response.as_mut()?;
        let mut clone = FetchAPIResponse::default();
        // Copy the fields that Background Fetch uses. CHECK the others.
        clone.url_list = original.url_list.clone();
        clone.status_code = original.status_code;
        clone.status_text = original.status_text.clone();
        clone.response_type = original.response_type;
        assert_eq!(clone.padding, original.padding);
        assert_eq!(clone.response_source, original.response_source);
        clone.headers = original.headers.clone();
        assert!(original.mime_type.is_none());
        assert!(original.request_method.is_none());
        clone.blob = clone_serialized_blob(&mut original.blob, queue);
        assert_eq!(clone.error, original.error);
        clone.response_time = original.response_time;
        assert!(original.cache_storage_cache_name.is_none());
        assert!(original.cache_storage_side_data_writer.is_none());
        assert!(original.cors_exposed_header_names.is_empty());
        assert!(original.cached_metadata.is_none());
        assert!(original.side_data_for_cache_put.is_none());
        assert!(original.parsed_headers.is_none());
        assert_eq!(clone.connection_info, original.connection_info);
        assert_eq!(
            clone.alpn_negotiated_protocol,
            original.alpn_negotiated_protocol
        );
        assert_eq!(clone.was_fetched_via_spdy, original.was_fetched_via_spdy);
        assert_eq!(clone.has_range_requested, original.has_range_requested);
        assert!(original.auth_challenge_info.is_none());
        assert_eq!(
            clone.request_include_credentials,
            original.request_include_credentials
        );
        assert_eq!(clone.timing_allow_passed, original.timing_allow_passed);
        Some(clone)
    }

    /// `BackgroundFetchSettledFetch::CloneRequest`. Returns `None` when
    /// `request` is null. `bodies` makes the copy of the body.
    ///
    /// The blob is cloned with [`clone_serialized_blob`], and the body with
    /// `bodies`. `service_worker_race_network_request_token` is not copied, as
    /// in the C++.
    pub fn clone_request(
        request: &mut Option<FetchAPIRequest>,
        queue: &TaskQueue,
        bodies: &dyn RequestBodyShare,
    ) -> Option<FetchAPIRequest> {
        let original = request.as_mut()?;
        // The blob is cloned first here. The C++ passes the blob among the
        // arguments of `New()`, whose evaluation order it leaves unspecified. The
        // clone does not depend on the other fields, so the order is not visible.
        let blob = clone_serialized_blob(&mut original.blob, queue);
        let body = original.body.as_ref().map(|body| bodies.share_body(body));
        Some(FetchAPIRequest {
            mode: original.mode,
            is_main_resource_load: original.is_main_resource_load,
            destination: original.destination,
            frame_type: original.frame_type,
            url: original.url.clone(),
            method: original.method.clone(),
            headers: original.headers.clone(),
            blob,
            body,
            request_initiator: original.request_initiator.clone(),
            navigation_redirect_chain: original.navigation_redirect_chain.clone(),
            referrer: original.referrer.clone(),
            credentials_mode: original.credentials_mode,
            cache_mode: original.cache_mode,
            redirect_mode: original.redirect_mode,
            integrity: original.integrity.clone(),
            priority: original.priority,
            fetch_window_id: original.fetch_window_id.clone(),
            keepalive: original.keepalive,
            is_reload: original.is_reload,
            is_history_navigation: original.is_history_navigation,
            devtools_stack_id: original.devtools_stack_id.clone(),
            trust_token_params: original.trust_token_params.clone(),
            target_address_space: original.target_address_space,
            service_worker_race_network_request_token: None,
        })
    }
}

/// The anonymous `CloneSerializedBlob`. The original's pending remote is moved
/// into a `Remote`, which calls `Clone` with the receiver of a new pipe. The
/// original keeps the new pending remote, and the copy gets the old one.
fn clone_serialized_blob(
    blob: &mut Option<SerializedBlob>,
    queue: &TaskQueue,
) -> Option<SerializedBlob> {
    let original = blob.as_mut()?;
    let (new_remote, new_receiver) = bindings::pipe::<dyn Blob>(queue);
    // Keep the new pipe in the original. The old pending remote moves out.
    let old_remote = std::mem::replace(&mut original.blob, new_remote);
    let blob_remote: Remote<dyn Blob> = old_remote.bind();
    blob_remote.call(move |blob| Blob::clone(blob, new_receiver));
    Some(SerializedBlob {
        uuid: original.uuid.clone(),
        content_type: original.content_type.clone(),
        size: original.size,
        blob: blob_remote.unbind(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body that must not be shared, for the requests that have no body.
    struct NoBodies;

    impl RequestBodyShare for NoBodies {
        fn share_body(&self, _body: &FetchAPIRequestBody) -> FetchAPIRequestBody {
            panic!("no request in these tests has a body");
        }
    }

    #[test]
    fn null_response_and_request_give_null_copies() {
        let queue = TaskQueue::default();
        let mut response = None;
        assert!(BackgroundFetchSettledFetch::clone_response(&mut response, &queue).is_none());
        let mut request = None;
        assert!(
            BackgroundFetchSettledFetch::clone_request(&mut request, &queue, &NoBodies).is_none()
        );
    }

    #[test]
    fn response_copies_the_fields_that_background_fetch_uses() {
        let queue = TaskQueue::default();
        let mut response = Some(FetchAPIResponse {
            status_code: 404,
            status_text: "Not Found".to_string(),
            url_list: Vec::new(),
            ..Default::default()
        });
        let clone = BackgroundFetchSettledFetch::clone_response(&mut response, &queue)
            .expect("a response was given");
        assert_eq!(clone.status_code, 404);
        assert_eq!(clone.status_text, "Not Found");
        assert!(clone.blob.is_none());
        assert_eq!(response.as_ref().map(|r| r.status_code), Some(404));
    }

    #[test]
    #[should_panic]
    fn response_with_a_mime_type_is_refused() {
        let queue = TaskQueue::default();
        let mut response = Some(FetchAPIResponse {
            mime_type: Some("text/plain".to_string()),
            ..Default::default()
        });
        let _ = BackgroundFetchSettledFetch::clone_response(&mut response, &queue);
    }
}
