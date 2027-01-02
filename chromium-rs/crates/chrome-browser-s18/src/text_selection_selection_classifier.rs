// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/text_selection/selection_classifier.h` and
//! `selection_classifier.cc`.
//!
//! The detectors and the classifier are traits, because their implementations
//! are in other files. Text is UTF-16 (`std::u16string`), so it is `&[u16]` and
//! `Vec<u16>`. The C++ `base::flat_set` is a `BTreeSet`, which keeps the same
//! order.
//!
//! The callbacks (`base::OnceCallback`) are `Box<dyn FnOnce>`.

use std::collections::BTreeSet;

use chromium_base::time::Time;
use ui_gfx_s1::range::Range;

/// `text_selection::SelectionCategory`. The enum order defines the tie-breaking
/// priority when two candidates overlap the selection equally: earlier values
/// win.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SelectionCategory {
    ForeignTimezone,
    MeasurementUnit,
    StreetAddress,
}

/// `ForeignTimezoneData`: a detected foreign time with a timezone.
#[derive(Clone, Debug, PartialEq)]
pub struct ForeignTimezoneData {
    /// The resolved UTC instant, anchored on today's local calendar date at
    /// detection time.
    pub utc_time: Time,
    /// The signed calendar-day delta between `utc_time` in the device's local
    /// timezone and today's local calendar date at detection time (-1, 0, +1,
    /// or +-2 across the date line).
    pub local_day_offset: i32,
}

/// `MeasurementUnitData`: a detected measurement unit conversion.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasurementUnitData {
    /// The formatted converted value, ready for UI display and clipboard copy.
    pub converted_display_text: Vec<u16>,
}

/// `StreetAddressData`: a detected physical street address.
#[derive(Clone, Debug, PartialEq)]
pub struct StreetAddressData {
    /// The normalized address query string, for map lookup.
    pub normalized_address: String,
}

/// `SelectionPayload`: the typed payload of a detected entity. Each alternative
/// maps to one `SelectionCategory` through [`category_for_payload`].
#[derive(Clone, Debug, PartialEq)]
pub enum SelectionPayload {
    ForeignTimezone(ForeignTimezoneData),
    MeasurementUnit(MeasurementUnitData),
    StreetAddress(StreetAddressData),
}

/// `CategoryForPayload`: the category of the active alternative of `payload`.
pub fn category_for_payload(payload: &SelectionPayload) -> SelectionCategory {
    match payload {
        SelectionPayload::ForeignTimezone(_) => SelectionCategory::ForeignTimezone,
        SelectionPayload::MeasurementUnit(_) => SelectionCategory::MeasurementUnit,
        SelectionPayload::StreetAddress(_) => SelectionCategory::StreetAddress,
    }
}

/// `text_selection::ClassifiedSelection`: the result of a classification.
#[derive(Clone, Debug, PartialEq)]
pub struct ClassifiedSelection {
    /// The entity text matched on the webpage, in UTF-16.
    pub matched_text: Vec<u16>,
    /// The typed, machine-usable entity payload.
    pub payload: SelectionPayload,
}

impl ClassifiedSelection {
    /// `ClassifiedSelection(std::u16string matched_text, SelectionPayload)`.
    pub fn new(matched_text: Vec<u16>, payload: SelectionPayload) -> Self {
        Self {
            matched_text,
            payload,
        }
    }

    /// `category()`: the category of the payload.
    pub fn category(&self) -> SelectionCategory {
        category_for_payload(&self.payload)
    }
}

/// `text_selection::DetectedSpan`: a candidate from one detector, before the
/// span filtering. `utf16_range` indexes the surrounding text that was passed
/// to `SelectionDetector::detect`.
#[derive(Clone, Debug, PartialEq)]
pub struct DetectedSpan {
    /// The range in the surrounding text, in UTF-16 code units.
    pub utf16_range: Range,
    /// The typed payload of the candidate.
    pub payload: SelectionPayload,
}

impl DetectedSpan {
    /// `DetectedSpan(gfx::Range utf16_range, SelectionPayload)`.
    pub fn new(utf16_range: Range, payload: SelectionPayload) -> Self {
        Self {
            utf16_range,
            payload,
        }
    }

    /// `category()`: the category of the payload.
    pub fn category(&self) -> SelectionCategory {
        category_for_payload(&self.payload)
    }
}

/// `SelectionDetector::DetectCallback`: gets the spans that were found.
pub type DetectCallback = Box<dyn FnOnce(Vec<DetectedSpan>)>;

/// `text_selection::SelectionDetector`: a pluggable on-device entity detector.
pub trait SelectionDetector {
    /// Returns the entity categories this detector can emit.
    fn get_supported_categories(&self) -> BTreeSet<SelectionCategory>;

    /// Scans `surrounding_text` for entities that belong to
    /// `eligible_categories`, and calls `callback` exactly once, either
    /// synchronously or later on the calling sequence. An implementation that
    /// calls back later must copy the text it keeps.
    fn detect(
        &mut self,
        surrounding_text: &[u16],
        eligible_categories: &BTreeSet<SelectionCategory>,
        default_region_code: &str,
        callback: DetectCallback,
    );
}

/// `SelectionClassifier::ClassifyCallback`: gets the classification, or `None`.
pub type ClassifyCallback = Box<dyn FnOnce(Option<ClassifiedSelection>)>;

/// `text_selection::SelectionClassifier`: classifies a user highlight.
pub trait SelectionClassifier {
    /// Classifies the highlight `selection_range`, in the UTF-16 code units of
    /// `surrounding_text`, and calls `callback` on the caller's sequence, either
    /// synchronously or later. `default_region_code` is a two-letter ISO country
    /// code, or empty if it is not known. Pending callbacks are dropped if the
    /// classifier is destroyed first.
    fn classify_selection(
        &mut self,
        surrounding_text: &[u16],
        selection_range: Range,
        eligible_categories: &BTreeSet<SelectionCategory>,
        default_region_code: &str,
        callback: ClassifyCallback,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measurement(text: &str) -> SelectionPayload {
        SelectionPayload::MeasurementUnit(MeasurementUnitData {
            converted_display_text: text.encode_utf16().collect(),
        })
    }

    #[test]
    fn category_follows_the_active_alternative() {
        let street = SelectionPayload::StreetAddress(StreetAddressData {
            normalized_address: "1600 Amphitheatre Pkwy".to_string(),
        });
        let foreign = SelectionPayload::ForeignTimezone(ForeignTimezoneData {
            utc_time: Time::default(),
            local_day_offset: 0,
        });
        assert_eq!(
            category_for_payload(&foreign),
            SelectionCategory::ForeignTimezone
        );
        assert_eq!(
            category_for_payload(&measurement("356\u{b0}F")),
            SelectionCategory::MeasurementUnit
        );
        assert_eq!(
            category_for_payload(&street),
            SelectionCategory::StreetAddress
        );
    }

    #[test]
    fn enum_order_is_the_tie_break_priority() {
        assert!(SelectionCategory::ForeignTimezone < SelectionCategory::MeasurementUnit);
        assert!(SelectionCategory::MeasurementUnit < SelectionCategory::StreetAddress);
    }

    #[test]
    fn classified_selection_and_detected_span_report_their_category() {
        let classified = ClassifiedSelection::new(
            "180\u{b0}C".encode_utf16().collect(),
            measurement("356\u{b0}F"),
        );
        assert_eq!(classified.category(), SelectionCategory::MeasurementUnit);
        assert_eq!(classified.matched_text.len(), 5);

        let span = DetectedSpan::new(Range::try_new(3, 7).unwrap(), measurement("x"));
        assert_eq!(span.category(), SelectionCategory::MeasurementUnit);
        assert_eq!(span.utf16_range.start(), 3);
        assert_eq!(span.utf16_range.end(), 7);
    }
}
