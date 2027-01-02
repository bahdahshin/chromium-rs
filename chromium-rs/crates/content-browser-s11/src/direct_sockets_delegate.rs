// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/direct_sockets_delegate.h`.

use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `content::DirectSocketsDelegate::ProtocolType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtocolType {
    Tcp,
    ConnectedUdp,
    BoundUdp,
    TcpServer,
}

/// `content::DirectSocketsDelegate::RequestDetails`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestDetails {
    pub address: String,
    pub port: u16,
    pub protocol: ProtocolType,
}

/// `content::DirectSocketsDelegate`: lets the embedder alter some operations
/// of the direct sockets service.
///
/// The C++ class takes `BrowserContext*` and `RenderFrameHost&`, which are
/// defined elsewhere. They are associated types here.
pub trait DirectSocketsDelegate {
    type BrowserContext: ?Sized;
    type RenderFrameHost: ?Sized;

    /// Allows the embedder to expose the API symbols in arbitrary contexts.
    fn are_direct_sockets_allowed(
        &self,
        browser_context: &Self::BrowserContext,
        origin: &Origin,
    ) -> bool;

    /// Allows embedders to introduce additional rules for specific
    /// addresses and ports.
    fn validate_request(&self, rfh: &mut Self::RenderFrameHost, details: &RequestDetails) -> bool;

    fn validate_request_for_shared_worker(
        &self,
        browser_context: &Self::BrowserContext,
        shared_worker_url: &GURL,
        details: &RequestDetails,
    ) -> bool;

    fn validate_request_for_service_worker(
        &self,
        browser_context: &Self::BrowserContext,
        origin: &Origin,
        details: &RequestDetails,
    ) -> bool;
}
