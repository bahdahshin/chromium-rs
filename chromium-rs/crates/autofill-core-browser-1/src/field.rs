// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the parts of `autofill_field.{h,cc}` that do not depend on the
//! `AutofillField` class.
//!
//! The `AutofillField` class itself is not ported. See `lib.rs`.

use std::collections::BTreeMap;
use std::fmt::Display;

/// `AutofillPredictionSource`. The values are persisted in UMA, so the numbers
/// are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(i32)]
pub enum AutofillPredictionSource {
    ServerCrowdsourcing = 0,
    ServerOverride = 1,
    Heuristics = 2,
    Autocomplete = 3,
    Rationalization = 4,
}

/// `AutofillPredictionSourceToStringView()`. The names are the ones the C++
/// code reports.
pub fn autofill_prediction_source_to_str(source: AutofillPredictionSource) -> &'static str {
    match source {
        AutofillPredictionSource::Heuristics => "Heuristics",
        AutofillPredictionSource::ServerCrowdsourcing => "ServerCrowdsourcing",
        AutofillPredictionSource::ServerOverride => "ServerOverride",
        AutofillPredictionSource::Autocomplete => "AutocompleteAttribute",
        AutofillPredictionSource::Rationalization => "Rationalization",
    }
}

/// `AutofillFormatStringSource`. Higher values overrule lower values, so the
/// derived ordering matches the C++ meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AutofillFormatStringSource {
    /// No format string set.
    Unset = 0,
    /// Set by local heuristics.
    Heuristics = 1,
    /// Set by a direct model response.
    ModelResult = 2,
    /// Set by an (Autofill) server response.
    Server = 3,
}

/// `FieldModifier`: how the value of a field was modified.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FieldModifier {
    User = 0,
    Autofill = 1,
}

/// `HtmlFieldMode`, from `common/html_field_types.h`, which is outside this
/// slice. The caller implements this trait for its own enum.
pub trait HtmlFieldMode: Copy + Eq + Ord {
    /// `HtmlFieldMode::kNone`.
    fn is_none(self) -> bool;
    /// `HtmlFieldModeToString()`.
    fn to_wire_string(self) -> String;
}

/// `Section::Autocomplete`: a section named by the `autocomplete` attribute.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Autocomplete<M> {
    pub section: String,
    pub mode: M,
}

/// `Section::FieldIdentifier`: a section derived from the first field in it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FieldIdentifier<R> {
    pub field_name: String,
    /// The frame index assigned by `Section::FromFieldIdentifier()`. It is not
    /// the `LocalFrameToken`.
    pub local_frame_id: usize,
    pub field_renderer_id: R,
}

/// The variants of `Section`. The derived ordering matches the C++ variant
/// ordering: `Default` < `Autocomplete` < `FieldIdentifier`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum SectionValue<M, R> {
    Default,
    Autocomplete(Autocomplete<M>),
    FieldIdentifier(FieldIdentifier<R>),
}

/// Stores information about the section of a field.
///
/// `M` is the HTML mode type and `R` is the renderer id type.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Section<M, R> {
    value: SectionValue<M, R>,
}

impl<M, R> Default for Section<M, R> {
    fn default() -> Self {
        Self {
            value: SectionValue::Default,
        }
    }
}

impl<M: HtmlFieldMode, R> Section<M, R> {
    /// `Section::FromAutocomplete()`. A section with an empty name and no mode
    /// is the default section.
    pub fn from_autocomplete(autocomplete: Autocomplete<M>) -> Self {
        if autocomplete.section.is_empty() && autocomplete.mode.is_none() {
            return Self::default();
        }
        Self {
            value: SectionValue::Autocomplete(autocomplete),
        }
    }
}

impl<M, R> Section<M, R> {
    /// `Section::FromFieldIdentifier()`.
    ///
    /// `frame_token_ids` maps each frame token to a consecutive integer. The
    /// integer is the frame id in the section. The map is shared by all fields
    /// of one form. Frame tokens are not put in the section because they must
    /// not reach a renderer.
    pub fn from_field_identifier<K: Ord>(
        host_frame: K,
        field_name: String,
        field_renderer_id: R,
        frame_token_ids: &mut BTreeMap<K, usize>,
    ) -> Self {
        let next_id = frame_token_ids.len();
        let generated_frame_id = *frame_token_ids.entry(host_frame).or_insert(next_id);
        Self {
            value: SectionValue::FieldIdentifier(FieldIdentifier {
                field_name,
                local_frame_id: generated_frame_id,
                field_renderer_id,
            }),
        }
    }

    /// `operator bool()`. True unless this is the default section.
    pub fn is_true(&self) -> bool {
        !self.is_default()
    }

    pub fn is_from_autocomplete(&self) -> bool {
        matches!(self.value, SectionValue::Autocomplete(_))
    }

    pub fn is_from_fieldidentifier(&self) -> bool {
        matches!(self.value, SectionValue::FieldIdentifier(_))
    }

    pub fn is_default(&self) -> bool {
        matches!(self.value, SectionValue::Default)
    }
}

impl<M: HtmlFieldMode, R: Display> Section<M, R> {
    /// `Section::ToString()`. The renderer uses this string. Fields without a
    /// mode get the suffix `-default`, so that `section--shipping street-address`
    /// and `shipping street-address` do not collide.
    pub fn to_section_string(&self) -> String {
        const DEFAULT_SECTION: &str = "-default";

        let section_name = match &self.value {
            SectionValue::Default => String::new(),
            SectionValue::Autocomplete(autocomplete) => {
                let suffix = if autocomplete.mode.is_none() {
                    DEFAULT_SECTION.to_string()
                } else {
                    format!("-{}", autocomplete.mode.to_wire_string())
                };
                format!("{}{}", autocomplete.section, suffix)
            }
            SectionValue::FieldIdentifier(identifier) => format!(
                "{}_{}_{}",
                identifier.field_name, identifier.local_frame_id, identifier.field_renderer_id
            ),
        };

        if section_name.is_empty() {
            DEFAULT_SECTION.to_string()
        } else {
            section_name
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    enum TestMode {
        None,
        Billing,
    }

    impl HtmlFieldMode for TestMode {
        fn is_none(self) -> bool {
            self == TestMode::None
        }

        fn to_wire_string(self) -> String {
            match self {
                TestMode::None => String::new(),
                TestMode::Billing => "billing".to_string(),
            }
        }
    }

    type TestSection = Section<TestMode, u32>;

    fn autocomplete(section: &str, mode: TestMode) -> Autocomplete<TestMode> {
        Autocomplete {
            section: section.to_string(),
            mode,
        }
    }

    #[test]
    fn prediction_source_names() {
        use AutofillPredictionSource as P;
        assert_eq!(
            autofill_prediction_source_to_str(P::Heuristics),
            "Heuristics"
        );
        assert_eq!(
            autofill_prediction_source_to_str(P::Autocomplete),
            "AutocompleteAttribute"
        );
        assert_eq!(
            autofill_prediction_source_to_str(P::ServerCrowdsourcing),
            "ServerCrowdsourcing"
        );
        assert_eq!(
            autofill_prediction_source_to_str(P::ServerOverride),
            "ServerOverride"
        );
        assert_eq!(
            autofill_prediction_source_to_str(P::Rationalization),
            "Rationalization"
        );
    }

    #[test]
    fn prediction_source_values_are_kept() {
        assert_eq!(AutofillPredictionSource::ServerCrowdsourcing as i32, 0);
        assert_eq!(AutofillPredictionSource::Rationalization as i32, 4);
    }

    #[test]
    fn format_string_source_ordering_matches_overrule_order() {
        assert!(AutofillFormatStringSource::Server > AutofillFormatStringSource::ModelResult);
        assert!(AutofillFormatStringSource::ModelResult > AutofillFormatStringSource::Heuristics);
        assert!(AutofillFormatStringSource::Heuristics > AutofillFormatStringSource::Unset);
    }

    #[test]
    fn field_modifier_ordering() {
        assert!(FieldModifier::Autofill > FieldModifier::User);
    }

    #[test]
    fn autocomplete_with_empty_name_and_no_mode_is_default() {
        let section = TestSection::from_autocomplete(autocomplete("", TestMode::None));
        assert!(section.is_default());
        assert!(!section.is_true());
        assert_eq!(section.to_section_string(), "-default");
    }

    #[test]
    fn autocomplete_with_mode_only_is_not_default() {
        let section = TestSection::from_autocomplete(autocomplete("", TestMode::Billing));
        assert!(section.is_from_autocomplete());
        assert!(section.is_true());
        assert_eq!(section.to_section_string(), "-billing");
    }

    #[test]
    fn autocomplete_without_mode_gets_default_suffix() {
        let section = TestSection::from_autocomplete(autocomplete("shipping", TestMode::None));
        assert_eq!(section.to_section_string(), "shipping-default");
    }

    #[test]
    fn autocomplete_with_mode_gets_mode_suffix() {
        let section = TestSection::from_autocomplete(autocomplete("shipping", TestMode::Billing));
        assert_eq!(section.to_section_string(), "shipping-billing");
    }

    #[test]
    fn field_identifier_frame_ids_are_consecutive_per_frame() {
        let mut frames: BTreeMap<&str, usize> = BTreeMap::new();
        let a = TestSection::from_field_identifier("frame-a", "name".into(), 5, &mut frames);
        let b = TestSection::from_field_identifier("frame-b", "name".into(), 6, &mut frames);
        let again = TestSection::from_field_identifier("frame-a", "x".into(), 7, &mut frames);
        assert!(a.is_from_fieldidentifier());
        assert_eq!(a.to_section_string(), "name_0_5");
        assert_eq!(b.to_section_string(), "name_1_6");
        assert_eq!(again.to_section_string(), "x_0_7");
        assert_eq!(frames.len(), 2);
    }

    #[test]
    fn default_section_is_default() {
        let section = TestSection::default();
        assert!(section.is_default());
        assert!(!section.is_from_autocomplete());
        assert!(!section.is_from_fieldidentifier());
    }

    #[test]
    fn sections_order_by_variant_then_fields() {
        let default = TestSection::default();
        let ac = TestSection::from_autocomplete(autocomplete("a", TestMode::None));
        let mut frames: BTreeMap<&str, usize> = BTreeMap::new();
        let fi = TestSection::from_field_identifier("f", "n".into(), 1, &mut frames);
        assert!(default < ac);
        assert!(ac < fi);
    }
}
