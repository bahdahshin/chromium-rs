// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/content/renderer/filter_utils.{h,cc}`.

use chromium_mojom::services::network::public::mojom::fetch_api::RequestDestination;
use chromium_proto::components::url_pattern_index::proto::rules::ElementType;

/// `subresource_filter::ToElementType`: maps the destination of a request to
/// the element type that the URL pattern index uses for it.
pub fn to_element_type(request_destination: RequestDestination) -> ElementType {
    match request_destination {
        RequestDestination::kAudio | RequestDestination::kVideo | RequestDestination::kTrack => {
            ElementType::ELEMENT_TYPE_MEDIA
        }
        RequestDestination::kEmbed | RequestDestination::kObject => {
            ElementType::ELEMENT_TYPE_OBJECT
        }
        RequestDestination::kImage => ElementType::ELEMENT_TYPE_IMAGE,
        RequestDestination::kFont => ElementType::ELEMENT_TYPE_FONT,
        RequestDestination::kFrame
        | RequestDestination::kFencedframe
        | RequestDestination::kIframe => ElementType::ELEMENT_TYPE_SUBDOCUMENT,
        RequestDestination::kScript
        | RequestDestination::kServiceWorker
        | RequestDestination::kAudioWorklet
        | RequestDestination::kPaintWorklet
        | RequestDestination::kSharedWorker => ElementType::ELEMENT_TYPE_SCRIPT,
        RequestDestination::kStyle | RequestDestination::kXslt => {
            ElementType::ELEMENT_TYPE_STYLESHEET
        }
        // The C++ notes that kEmpty could also map to
        // ELEMENT_TYPE_PING and ELEMENT_TYPE_XML_HTTP_REQUEST (crbug 373691046).
        RequestDestination::kEmpty => ElementType::ELEMENT_TYPE_OTHER,
        RequestDestination::kWebBundle => ElementType::ELEMENT_TYPE_WEBBUNDLE,
        // kDocument, kWebIdentity, kCompressionDictionary, kReport, kManifest
        // and every destination that the C++ switch does not name.
        _ => ElementType::ELEMENT_TYPE_UNSPECIFIED,
    }
}
