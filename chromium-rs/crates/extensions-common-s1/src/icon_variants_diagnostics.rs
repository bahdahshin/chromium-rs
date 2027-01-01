// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/icons/extension_icon_variants_diagnostics.{h,cc}`:
//! the diagnostics of the `icon_variants` manifest key.

/// `diagnostics::icon_variants::Id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    EmptyIconVariant,
    FailedToParse,
    IconVariantColorSchemeInvalid,
    IconVariantColorSchemesType,
    IconVariantsEmpty,
    IconVariantsInvalid,
    IconVariantSizeInvalid,
    IconVariantsKeyMustBeAList,
    IconVariantsNotEnabled,
    IconVariantsInvalidMimeType,
    IconVariantPathInvalid,
}

/// `diagnostics::icon_variants::Severity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Severity {
    /// A condition that prevents an extension from loading.
    Error,
    /// A condition that does not prevent extension loading, but can be shown.
    Warning,
}

/// `diagnostics::icon_variants::Surface`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Surface {
    Manifest,
    Api,
}

/// `diagnostics::icon_variants::Feature`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Feature {
    IconVariants,
}

/// `diagnostics::icon_variants::Diagnostic`. `message` is `None` where the C++
/// has a null pointer: for a lookup that finds nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub feature: Feature,
    pub id: Id,
    pub surface: Surface,
    pub severity: Severity,
    pub message: Option<&'static str>,
}

impl Default for Diagnostic {
    /// The value-initialized `Diagnostic()` of the C++: every enum has its
    /// first value, and the message is null.
    fn default() -> Self {
        Diagnostic {
            feature: Feature::IconVariants,
            id: Id::EmptyIconVariant,
            surface: Surface::Manifest,
            severity: Severity::Error,
            message: None,
        }
    }
}

/// `diagnostics[]`: the table of all the diagnostics, in the C++ order.
const DIAGNOSTICS: [Diagnostic; 11] = [
    diagnostic(Id::FailedToParse, "Failed to parse."),
    diagnostic(
        Id::IconVariantsEmpty,
        "There are no usable 'icon_variants'.",
    ),
    diagnostic(Id::EmptyIconVariant, "Icon variant is empty."),
    diagnostic(
        Id::IconVariantSizeInvalid,
        "Icon variant 'size' is not valid.",
    ),
    diagnostic(Id::IconVariantsInvalid, "'icon_variants' is not valid."),
    diagnostic(
        Id::IconVariantsKeyMustBeAList,
        "'icon_variants' must be a list.",
    ),
    diagnostic(
        Id::IconVariantColorSchemesType,
        "Unexpected 'color_schemes' type.",
    ),
    diagnostic(
        Id::IconVariantColorSchemeInvalid,
        "Unexpected 'color_scheme'.",
    ),
    diagnostic(Id::IconVariantsNotEnabled, "'icon_variants' not enabled."),
    diagnostic(
        Id::IconVariantsInvalidMimeType,
        "'icon_variants' file path unsupported mime type.",
    ),
    diagnostic(
        Id::IconVariantPathInvalid,
        "'icon_variants' invalid file path.",
    ),
];

/// One entry of `DIAGNOSTICS`: a warning on the manifest surface.
const fn diagnostic(id: Id, message: &'static str) -> Diagnostic {
    Diagnostic {
        feature: Feature::IconVariants,
        id,
        surface: Surface::Manifest,
        severity: Severity::Warning,
        message: Some(message),
    }
}

/// `GetDiagnostic()`. Returns the first diagnostic with the feature and id. A
/// lookup that finds nothing gives `Diagnostic::default()`, as the C++ gives
/// `Diagnostic()`.
pub fn get_diagnostic(feature: Feature, id: Id) -> Diagnostic {
    DIAGNOSTICS
        .iter()
        .find(|diagnostic| diagnostic.feature == feature && diagnostic.id == id)
        .copied()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_gives_the_table_entry() {
        let diagnostic = get_diagnostic(Feature::IconVariants, Id::FailedToParse);
        assert_eq!(diagnostic.id, Id::FailedToParse);
        assert_eq!(diagnostic.surface, Surface::Manifest);
        assert_eq!(diagnostic.severity, Severity::Warning);
        assert_eq!(diagnostic.message, Some("Failed to parse."));
        assert_eq!(
            get_diagnostic(Feature::IconVariants, Id::IconVariantPathInvalid).message,
            Some("'icon_variants' invalid file path.")
        );
    }

    #[test]
    fn every_id_has_a_message() {
        let ids = [
            Id::EmptyIconVariant,
            Id::FailedToParse,
            Id::IconVariantColorSchemeInvalid,
            Id::IconVariantColorSchemesType,
            Id::IconVariantsEmpty,
            Id::IconVariantsInvalid,
            Id::IconVariantSizeInvalid,
            Id::IconVariantsKeyMustBeAList,
            Id::IconVariantsNotEnabled,
            Id::IconVariantsInvalidMimeType,
            Id::IconVariantPathInvalid,
        ];
        for id in ids {
            let diagnostic = get_diagnostic(Feature::IconVariants, id);
            assert_eq!(diagnostic.id, id);
            assert!(diagnostic.message.is_some());
        }
    }

    #[test]
    fn default_is_the_value_initialized_diagnostic() {
        let diagnostic = Diagnostic::default();
        assert_eq!(diagnostic.feature, Feature::IconVariants);
        assert_eq!(diagnostic.id, Id::EmptyIconVariant);
        assert_eq!(diagnostic.surface, Surface::Manifest);
        assert_eq!(diagnostic.severity, Severity::Error);
        assert_eq!(diagnostic.message, None);
    }
}
