// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the declarations in
//! `third_party/blink/public/common/loader/throttling_url_loader.h`.
//!
//! The class `ThrottlingURLLoader` is defined in
//! `third_party/blink/common/loader/throttling_url_loader.cc`, which is not in
//! this slice, and it holds the mojo endpoints of the load. Only its
//! declarations that do not need that state are here.

use chromium_mojom::bindings::DataPipeConsumer;
use chromium_mojom::mojo::public::mojom::base::big_buffer::BigBuffer;
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_extras_s1::redirect_info::RedirectInfo;

/// `ThrottlingURLLoader::kFollowRedirectReason`: the reason used when the
/// loader is reset to follow a redirect.
pub const FOLLOW_REDIRECT_REASON: &str = "FollowRedirect";

/// `ThrottlingURLLoader::ClientReceiverDelegate`: overrides some of the
/// handling of the `URLLoaderClient` calls that the loader receives.
///
/// The stages that are not in this trait (`OnTransferSizeUpdated()`,
/// `OnReceiveEarlyHints()`, `OnUploadProgress()`) keep the default behaviour
/// of the loader.
pub trait ClientReceiverDelegate {
    /// Called at the end of `OnReceiveRedirect()`, instead of forwarding the
    /// redirect to the client.
    fn end_receive_redirect(
        &self,
        redirect_info: &RedirectInfo,
        response_head: Box<URLResponseHead>,
    );

    /// Called at the start of `OnReceiveResponse()`. It replaces the whole
    /// behaviour of that method.
    fn on_receive_response(
        &self,
        response_head: Box<URLResponseHead>,
        body: DataPipeConsumer,
        cached_metadata: Option<BigBuffer>,
    );

    /// Called at the start of `OnComplete()`. It replaces the whole behaviour
    /// of that method.
    fn on_complete(&self, status: &URLLoaderCompletionStatus);

    /// Called when a loading stage is canceled by throttles or by a mojo
    /// disconnection. `status` is built by the loader.
    fn cancel_with_status(&self, status: &URLLoaderCompletionStatus);
}
