// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/lens_suggest_inputs_utils.h`.
//!
//! The header has no `.cc`. Its callback type is a `base::OnceCallback` that
//! receives the `lens::proto::LensOverlaySuggestInputs` of the Lens overlay
//! response, if it exists.

use chromium_proto::components::lens::proto::server::lens_overlay_response::LensOverlaySuggestInputs;

/// `LensOverlaySuggestInputsCallback`: receives the suggest inputs when they
/// are ready, or `None` if they do not exist.
pub type LensOverlaySuggestInputsCallback = Box<dyn FnOnce(Option<LensOverlaySuggestInputs>)>;

/// `AreLensSuggestInputsReady`: true if the inputs exist and have a search
/// session id, a contextual visual input type and an encoded request id.
pub fn are_lens_suggest_inputs_ready(suggest_inputs: Option<&LensOverlaySuggestInputs>) -> bool {
    suggest_inputs.is_some_and(|inputs| {
        inputs.search_session_id.is_some()
            && inputs.contextual_visual_input_type.is_some()
            && inputs.encoded_request_id.is_some()
    })
}

/// `PaywallSignal`: whether a paywall signal was seen. The values are
/// persisted to logs; entries should not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaywallSignal {
    /// Whether the paywall signal was unavailable because the page content was
    /// not available.
    Unknown = 0,
    /// Whether the paywall signal was present on the current page.
    SignalPresent = 1,
    /// Whether the paywall signal was not present on the current page.
    SignalNotPresent = 2,
}

impl PaywallSignal {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SignalNotPresent;
}
