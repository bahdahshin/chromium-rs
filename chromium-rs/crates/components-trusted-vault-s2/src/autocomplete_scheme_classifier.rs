// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/autocomplete_scheme_classifier.h`: the
//! interface of the classifier of URL schemes.

use chromium_proto::third_party::metrics_proto::omnibox_input_type::OmniboxInputType;

/// `AutocompleteSchemeClassifier`.
pub trait AutocompleteSchemeClassifier {
    /// Checks `scheme` and returns the type of the input if the scheme is known
    /// and not blocked. Returns `OmniboxInputType::EMPTY` if it is unknown or
    /// the classifier implementation cannot handle it.
    ///
    /// `scheme` is `std::string` in C++, so it is bytes here.
    fn get_input_type_for_scheme(&self, scheme: &[u8]) -> OmniboxInputType;
}
