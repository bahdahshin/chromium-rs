// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/multistep_filter/core/data_models/url_filter_suggestion.{h,cc}`.

use chromium_base::time::Time;
use components_device_event_log_s1::filter_suggestion_candidate::FilterSuggestionCandidateAttribute;
use url_s2::gurl::GURL;

/// `multistep_filter::FilterAttributeUiLabel`: the UI label and value of one
/// filter attribute of a suggestion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterAttributeUiLabel {
    /// The key of the filter attribute.
    pub key: String,
    /// The UI label of the filter attribute.
    pub attribute_label: Vec<u16>,
    /// The value of the filter attribute.
    pub attribute_value: Vec<u16>,
}

impl FilterAttributeUiLabel {
    /// The C++ constructor `FilterAttributeUiLabel(FilterSuggestionCandidateAttribute)`.
    pub fn new(candidate_attribute: FilterSuggestionCandidateAttribute) -> Self {
        Self {
            key: candidate_attribute.key,
            attribute_label: candidate_attribute.label,
            attribute_value: candidate_attribute.value,
        }
    }

    /// `FilterAttributeUiLabel::ToString`.
    pub fn to_string_repr(&self) -> String {
        format!(
            "FilterAttributeUiLabel(key={}, label={}, value={})",
            self.key,
            String::from_utf16_lossy(&self.attribute_label),
            String::from_utf16_lossy(&self.attribute_value)
        )
    }
}

/// `UrlFilterSuggestion::Params`: the arguments of the constructor. The
/// defaults are those of the C++ default member initializers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Params {
    /// The URL to navigate to when the suggestion is applied.
    pub navigation_url: GURL,
    /// The host of the URL from which this suggestion was generated.
    pub source_host: Vec<u16>,
    /// The timestamp when the annotation was created.
    pub extraction_timestamp: Time,
    /// The filter attribute UI labels and values of the suggestion.
    pub attribute_ui_labels: Vec<FilterAttributeUiLabel>,
    /// The ID of the navigation that triggered this suggestion.
    pub triggering_navigation_id: i64,
    /// The host of the original triggering navigation.
    pub triggering_host: String,
    /// The identifier classifying the purpose of the annotation.
    pub task_type: String,
    /// The localized message string to be shown to the user.
    pub suggestion_message: Vec<u16>,
    /// The short cue string to display in the Omnibox.
    pub short_suggestion_message: Vec<u16>,
}

/// `multistep_filter::UrlFilterSuggestion`.
#[derive(Clone, Debug, PartialEq)]
pub struct UrlFilterSuggestion {
    /// The URL to navigate to when the suggestion is applied.
    pub navigation_url: GURL,
    /// The host of the URL from which this suggestion was generated.
    pub source_host: Vec<u16>,
    /// The timestamp when the annotation was created which was used to generate
    /// the suggestion.
    pub extraction_timestamp: Time,
    /// List of filter attribute UI labels and values for the suggestion. The
    /// order follows that of the filter suggestion candidate's attributes.
    pub attribute_ui_labels: Vec<FilterAttributeUiLabel>,
    /// The ID of the navigation that triggered this suggestion.
    pub triggering_navigation_id: i64,
    /// The host of the original triggering navigation. Used only for logging.
    pub triggering_host: String,
    /// The identifier classifying the purpose of the annotation.
    pub task_type: String,
    /// The localized message string to be shown to the user.
    pub suggestion_message: Vec<u16>,
    /// The short cue string to display in the Omnibox.
    pub short_suggestion_message: Vec<u16>,
}

impl UrlFilterSuggestion {
    /// The C++ constructor `UrlFilterSuggestion(Params)`.
    pub fn new(params: Params) -> Self {
        Self {
            navigation_url: params.navigation_url,
            source_host: params.source_host,
            extraction_timestamp: params.extraction_timestamp,
            attribute_ui_labels: params.attribute_ui_labels,
            triggering_navigation_id: params.triggering_navigation_id,
            triggering_host: params.triggering_host,
            task_type: params.task_type,
            suggestion_message: params.suggestion_message,
            short_suggestion_message: params.short_suggestion_message,
        }
    }

    /// `UrlFilterSuggestion::ToString`. The spec of a GURL is ASCII, so it is
    /// copied as text. The optional messages are left out when they are empty.
    pub fn to_string_repr(&self) -> String {
        let attribute_strings: Vec<String> = self
            .attribute_ui_labels
            .iter()
            .map(FilterAttributeUiLabel::to_string_repr)
            .collect();
        let message_suffix = if self.suggestion_message.is_empty() {
            String::new()
        } else {
            format!(
                ", suggestion_message={}",
                String::from_utf16_lossy(&self.suggestion_message)
            )
        };
        let short_message_suffix = if self.short_suggestion_message.is_empty() {
            String::new()
        } else {
            format!(
                ", short_suggestion_message={}",
                String::from_utf16_lossy(&self.short_suggestion_message)
            )
        };
        format!(
            "UrlFilterSuggestion(navigation_url={}, source_host={}, extraction_timestamp={}, attribute_ui_labels=[{}], triggering_navigation_id={}, triggering_host={}, task_type={}{}{})",
            String::from_utf8_lossy(self.navigation_url.spec()),
            String::from_utf16_lossy(&self.source_host),
            self.extraction_timestamp.since_origin().in_micros(),
            attribute_strings.join(", "),
            self.triggering_navigation_id,
            self.triggering_host,
            self.task_type,
            message_suffix,
            short_message_suffix
        )
    }
}
