// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `platform/loader/mixed_content.h` and `.cc`: helper functions for
//! mixed content checks.

use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_request::RequestContextType;

/// `MixedContentContextType` (the mojom enum of `blink.mojom`, which no
/// crate has).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MixedContentContextType {
    NotMixedContent,
    Blockable,
    OptionallyBlockable,
    ShouldBeBlockable,
}

/// `MixedContent::CheckModeForPlugin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckModeForPlugin {
    Strict,
    Lax,
}

/// `MixedContent::ContextTypeFromRequestContext`.
///
/// # Panics
///
/// Panics for `UNSPECIFIED`, as the C++ NOTREACHED does.
pub fn context_type_from_request_context(
    context: RequestContextType,
    check_mode_for_plugin: CheckModeForPlugin,
) -> MixedContentContextType {
    match context {
        // "Optionally-blockable" mixed content
        RequestContextType::AUDIO | RequestContextType::IMAGE | RequestContextType::VIDEO => {
            MixedContentContextType::OptionallyBlockable
        }
        // Plugins! Oh how dearly we love plugin-loaded content!
        RequestContextType::PLUGIN => match check_mode_for_plugin {
            CheckModeForPlugin::Strict => MixedContentContextType::Blockable,
            CheckModeForPlugin::Lax => MixedContentContextType::OptionallyBlockable,
        },
        // "Blockable" mixed content
        RequestContextType::BEACON
        | RequestContextType::CSP_REPORT
        | RequestContextType::EMBED
        | RequestContextType::EVENT_SOURCE
        | RequestContextType::FAVICON
        | RequestContextType::FETCH
        | RequestContextType::FONT
        | RequestContextType::FORM
        | RequestContextType::FRAME
        | RequestContextType::HYPERLINK
        | RequestContextType::IFRAME
        | RequestContextType::IMAGE_SET
        | RequestContextType::INTERNAL
        | RequestContextType::JSON
        | RequestContextType::LOCATION
        | RequestContextType::MANIFEST
        | RequestContextType::OBJECT
        | RequestContextType::PING
        | RequestContextType::PREFETCH
        | RequestContextType::SCRIPT
        | RequestContextType::SERVICE_WORKER
        | RequestContextType::SHARED_WORKER
        | RequestContextType::SPECULATION_RULES
        | RequestContextType::STYLE
        | RequestContextType::SUBRESOURCE
        | RequestContextType::SUBRESOURCE_WEBBUNDLE
        | RequestContextType::TEXT
        | RequestContextType::TRACK
        | RequestContextType::WORKER
        | RequestContextType::XML_HTTP_REQUEST
        | RequestContextType::XSLT => MixedContentContextType::Blockable,
        // The C++ notes that these contexts should be blocked, but are not yet.
        RequestContextType::DOWNLOAD => MixedContentContextType::ShouldBeBlockable,
        RequestContextType::UNSPECIFIED => {
            unreachable!("UNSPECIFIED is not a request context of a mixed content check")
        }
    }
}
