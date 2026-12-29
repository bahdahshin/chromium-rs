// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/label_source_util.{h,cc}`.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormFieldData_LabelSource;

/// `LabelSourceToString(label_source)`. These values are persisted to logs, so
/// they must not be renamed.
pub fn label_source_to_string(label_source: FormFieldData_LabelSource) -> &'static str {
    match label_source {
        FormFieldData_LabelSource::kUnknown => "NoLabel",
        FormFieldData_LabelSource::kLabelTag => "LabelTag",
        FormFieldData_LabelSource::kPTag => "PTag",
        FormFieldData_LabelSource::kDivTable => "DivTable",
        FormFieldData_LabelSource::kTdTag => "TdTag",
        FormFieldData_LabelSource::kDdTag => "DdTag",
        FormFieldData_LabelSource::kLiTag => "LiTag",
        FormFieldData_LabelSource::kPlaceHolder => "Placeholder",
        FormFieldData_LabelSource::kAriaLabel => "AriaLabel",
        FormFieldData_LabelSource::kCombined => "Combined",
        FormFieldData_LabelSource::kValue => "Value",
        FormFieldData_LabelSource::kForId => "ForId",
        FormFieldData_LabelSource::kForName => "ForName",
        FormFieldData_LabelSource::kOverlayingLabel => "OverlayingLabel",
        FormFieldData_LabelSource::kCustomFormControlScript => "CustomFormControlScript",
    }
}

/// `IsLabelHigherQualityThanPlaceholder(label_source)`.
///
/// Prior to `AutofillBetterLocalHeuristicPlaceholderSupport`, the renderer
/// prioritized placeholders lower than labels assigned with the for-attribute
/// and labels inferred via `InferLabelFromSibling()`. This same prioritization
/// is reflected here. It's unclear whether this is the right prioritization.
pub fn is_label_higher_quality_than_placeholder(label_source: FormFieldData_LabelSource) -> bool {
    match label_source {
        FormFieldData_LabelSource::kCombined
        | FormFieldData_LabelSource::kCustomFormControlScript
        | FormFieldData_LabelSource::kForId
        | FormFieldData_LabelSource::kForName
        | FormFieldData_LabelSource::kLabelTag
        | FormFieldData_LabelSource::kPTag => true,
        FormFieldData_LabelSource::kAriaLabel
        | FormFieldData_LabelSource::kDdTag
        | FormFieldData_LabelSource::kDivTable
        | FormFieldData_LabelSource::kLiTag
        | FormFieldData_LabelSource::kOverlayingLabel
        | FormFieldData_LabelSource::kPlaceHolder
        | FormFieldData_LabelSource::kTdTag
        | FormFieldData_LabelSource::kUnknown
        | FormFieldData_LabelSource::kValue => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_are_the_logged_names() {
        assert_eq!(
            label_source_to_string(FormFieldData_LabelSource::kUnknown),
            "NoLabel"
        );
        assert_eq!(
            label_source_to_string(FormFieldData_LabelSource::kCustomFormControlScript),
            "CustomFormControlScript"
        );
    }

    #[test]
    fn placeholder_priority() {
        assert!(is_label_higher_quality_than_placeholder(
            FormFieldData_LabelSource::kForId
        ));
        assert!(!is_label_higher_quality_than_placeholder(
            FormFieldData_LabelSource::kPlaceHolder
        ));
    }
}
