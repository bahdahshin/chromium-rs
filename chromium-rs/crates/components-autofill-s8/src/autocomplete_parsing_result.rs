// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `AutocompleteParsingResult`, a struct of `components/autofill/core/common/
//! autocomplete_parsing_util.h`, and its `ToString()` from
//! `autocomplete_parsing_util.cc`. The parsing functions of that header are not
//! ported here. No crate has the header.

use std::fmt;

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::{
    HtmlFieldMode, HtmlFieldType,
};
use components_autofill_s3::html_field_types::{
    field_type_to_string_view, html_field_mode_to_string_view,
};

/// `AutocompleteParsingResult`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutocompleteParsingResult {
    /// The string after "section-".
    pub section: String,
    pub mode: HtmlFieldMode,
    /// Type hints are parsed and validated, but otherwise unused.
    pub field_type: HtmlFieldType,
    /// Whether the field has a `webauthn` token.
    pub webauthn: bool,
    /// Whether the field has a `webidentity` token.
    pub webidentity: bool,
    /// Whether the field has an `email-verification-token` token.
    pub email_verification_token: bool,
}

/// `AutocompleteParsingResult::ToString()`: through `Display`, so that
/// `to_string()` gives the C++ text.
impl fmt::Display for AutocompleteParsingResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "section=\"{}\" mode={} field_type={} webauthn={} webidentity={} email_verification_token={}",
            self.section,
            html_field_mode_to_string_view(self.mode),
            field_type_to_string_view(self.field_type),
            self.webauthn,
            self.webidentity,
            self.email_verification_token,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_lists_every_member() {
        let result = AutocompleteParsingResult {
            section: "shipping".to_string(),
            webauthn: true,
            ..Default::default()
        };
        assert_eq!(
            result.to_string(),
            format!(
                "section=\"shipping\" mode={} field_type={} webauthn=true webidentity=false email_verification_token=false",
                html_field_mode_to_string_view(HtmlFieldMode::default()),
                field_type_to_string_view(HtmlFieldType::default()),
            )
        );
    }
}
