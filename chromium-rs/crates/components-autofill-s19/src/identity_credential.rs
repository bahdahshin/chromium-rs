// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/identity_credential/identity_credential.h`
//! and `.cc`: a federated identity credential that can be used for autofill.

use std::collections::BTreeMap;

use components_autofill_s4::field_types::FieldType;
use ui_gfx_s1::image::Image;
use url_s2::gurl::GURL;

/// `IdentityCredential`. The C++ `std::u16string` values are `Vec<u16>`.
///
/// The copy and move operations of the C++ class are the Rust ones, and the
/// `operator==` is the derived `PartialEq`.
#[derive(Clone, Default, PartialEq)]
pub struct IdentityCredential {
    /// The URL of the identity provider's configuration.
    pub idp_config_url: GURL,
    /// The account id.
    pub account_id: String,
    /// The identity provider's name, as shown to the user.
    pub idp_for_display: Vec<u16>,
    /// The main text of the credential.
    pub main_text: Vec<u16>,
    /// The values of the fields, by field type. The map is ordered by key, as
    /// the C++ `std::map` is.
    pub fields: BTreeMap<FieldType, Vec<u16>>,
    /// The custom icon of the credential.
    pub custom_icon: Image,
}

impl IdentityCredential {
    /// The constructor. The arguments are stored as they are given.
    pub fn new(
        idp_config_url: GURL,
        account_id: String,
        idp_for_display: Vec<u16>,
        main_text: Vec<u16>,
        fields: BTreeMap<FieldType, Vec<u16>>,
        custom_icon: Image,
    ) -> Self {
        Self {
            idp_config_url,
            account_id,
            idp_for_display,
            main_text,
            fields,
            custom_icon,
        }
    }
}
