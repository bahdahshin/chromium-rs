// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/guest_view/browser/slim_web_view/request_utils.h` and
//! `.cc`.

use std::collections::BTreeSet;

use chromium_mojom::services::network::public::mojom::fetch_api::RequestDestination;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use services_network_s6::resource_request::ResourceRequest;

/// `guest_view::RequestResourceType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RequestResourceType {
    MainFrame,
    SubFrame,
    Stylesheet,
    Script,
    Image,
    Font,
    Object,
    Xhr,
    Ping,
    CspReport,
    Media,
    WebSocket,
    WebTransport,
    WebBundle,
    Other,
}

impl RequestResourceType {
    /// `kMinValue`.
    pub const MIN_VALUE: Self = Self::MainFrame;
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Other;
}

/// `RequestResourceTypeSet`: `base::EnumSet<RequestResourceType>`.
pub type RequestResourceTypeSet = BTreeSet<RequestResourceType>;

/// `BeforeSendHeadersParams`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BeforeSendHeadersParams {
    pub resource_types: RequestResourceTypeSet,
    pub include_sub_frame_requests: bool,
    pub add_headers: HttpRequestHeaders,
}

impl Default for BeforeSendHeadersParams {
    fn default() -> Self {
        Self {
            resource_types: RequestResourceTypeSet::new(),
            include_sub_frame_requests: true,
            add_headers: HttpRequestHeaders::default(),
        }
    }
}

impl BeforeSendHeadersParams {
    /// `IsEmpty()`.
    pub fn is_empty(&self) -> bool {
        self.resource_types.is_empty() || self.add_headers.is_empty()
    }
}

/// `OriginCheckParams`. `M` is the URL pattern matcher, which is
/// `url_pattern::SimpleUrlPatternMatcher` in C++.
#[derive(Debug)]
pub struct OriginCheckParams<M> {
    pub resource_types: RequestResourceTypeSet,
    pub allowed_origin_patterns: Vec<M>,
}

impl<M> Default for OriginCheckParams<M> {
    fn default() -> Self {
        Self {
            resource_types: RequestResourceTypeSet::new(),
            allowed_origin_patterns: Vec::new(),
        }
    }
}

impl<M> OriginCheckParams<M> {
    /// `IsEmpty()`.
    pub fn is_empty(&self) -> bool {
        self.resource_types.is_empty() || self.allowed_origin_patterns.is_empty()
    }
}

/// `ParseRequestResourceType(text)`: the resource type for a name such as
/// "main_frame", or `None`. The name must match exactly.
pub fn parse_request_resource_type(text: &str) -> Option<RequestResourceType> {
    use RequestResourceType as T;
    Some(match text {
        "main_frame" => T::MainFrame,
        "sub_frame" => T::SubFrame,
        "stylesheet" => T::Stylesheet,
        "script" => T::Script,
        "image" => T::Image,
        "font" => T::Font,
        "object" => T::Object,
        "xmlhttprequest" => T::Xhr,
        "ping" => T::Ping,
        "csp_report" => T::CspReport,
        "media" => T::Media,
        "websocket" => T::WebSocket,
        "webtransport" => T::WebTransport,
        "webbundle" => T::WebBundle,
        "other" => T::Other,
        _ => return None,
    })
}

/// `RequestResourceTypeFromResourceRequest(request)`.
pub fn request_resource_type_from_resource_request(
    request: &ResourceRequest,
) -> RequestResourceType {
    use RequestResourceType as T;
    if request.url.scheme_is(b"ws") || request.url.scheme_is(b"wss") {
        return T::WebSocket;
    }
    if request.headers.has_header(b"Content-Disposition") {
        // This is a heuristic for whether the request is for a download.
        return T::Other;
    }
    if request.is_fetch_like_api {
        return T::Xhr;
    }
    match request.destination {
        RequestDestination::kDocument => T::MainFrame,
        RequestDestination::kIframe
        | RequestDestination::kFrame
        | RequestDestination::kFencedframe => T::SubFrame,
        RequestDestination::kStyle | RequestDestination::kXslt => T::Stylesheet,
        RequestDestination::kJson | RequestDestination::kScript | RequestDestination::kText => {
            T::Script
        }
        RequestDestination::kImage => T::Image,
        RequestDestination::kFont => T::Font,
        RequestDestination::kObject | RequestDestination::kEmbed => T::Object,
        RequestDestination::kAudio | RequestDestination::kTrack | RequestDestination::kVideo => {
            T::Media
        }
        RequestDestination::kWorker
        | RequestDestination::kSharedWorker
        | RequestDestination::kServiceWorker => T::Script,
        RequestDestination::kReport => T::CspReport,
        RequestDestination::kEmpty => {
            if request.keepalive {
                T::Ping
            } else {
                T::Other
            }
        }
        RequestDestination::kWebBundle => T::WebBundle,
        RequestDestination::kAudioWorklet
        | RequestDestination::kManifest
        | RequestDestination::kPaintWorklet
        | RequestDestination::kWebIdentity
        | RequestDestination::kEmailVerification
        | RequestDestination::kCompressionDictionary
        | RequestDestination::kSpeculationRules => T::Other,
    }
}
