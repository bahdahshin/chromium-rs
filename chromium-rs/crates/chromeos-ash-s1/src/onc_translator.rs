// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/onc/onc_translator.h`.
//!
//! This file is an interface only. The implementation is in
//! `onc_translator_onc_to_shill.cc` and `onc_translator_shill_to_onc.cc`, which
//! are not in this crate. The caller supplies an implementation of
//! [`OncTranslator`].

use chromeos_components_s1::onc_signature::OncValueSignature;
use chromium_base::value::Dict;
use components_viz_s1::onc_constants::OncSource;

/// `ash::onc::TranslateONCObjectToShill` and `TranslateShillServiceToONCPart`.
pub trait OncTranslator {
    /// The network state that the caller passes along, `ash::NetworkState`.
    type NetworkState;

    /// Translates an ONC object to a Shill dictionary.
    fn translate_onc_object_to_shill(
        signature: &OncValueSignature,
        onc_object: &Dict,
        onc_source: OncSource,
    ) -> Dict;

    /// Translates the part of a Shill service dictionary that ONC describes.
    fn translate_shill_service_to_onc_part(
        shill_dictionary: &Dict,
        onc_source: OncSource,
        onc_signature: &OncValueSignature,
        network_state: Option<&Self::NetworkState>,
    ) -> Dict;
}
