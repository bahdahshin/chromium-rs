// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/multistep_filter/core/data_models/filter_suggestion_candidate.{h,cc}`:
//! a filter suggestion that the server generates, and its attributes.
//!
//! `base::Uuid` (`base/uuid.h`) is in no crate. The port keeps its canonical
//! lowercase text, which is all that this file reads, in [`Uuid`]. Parsing is
//! not ported. `std::u16string` values are `Vec<u16>`, and `base::UTF16ToUTF8`
//! is [`String::from_utf16_lossy`], which writes U+FFFD for an unpaired
//! surrogate.

use url_s2::gurl::GURL;

/// `base::Uuid`: the canonical lowercase text of a UUID, as the C++ class keeps
/// it. [`Uuid::default`] is the empty UUID, which is not valid.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Uuid {
    lowercase: String,
}

impl Uuid {
    /// Holds `lowercase` as it is. The caller gives the text of a
    /// `ParseLowercase` result.
    pub fn from_lowercase_string(lowercase: &str) -> Self {
        Self {
            lowercase: lowercase.to_owned(),
        }
    }

    /// `Uuid::AsLowercaseString`.
    pub fn as_lowercase_string(&self) -> &str {
        &self.lowercase
    }
}

/// `multistep_filter::FilterSuggestionCandidateAttribute`: a filter that is
/// applied to a suggestion.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilterSuggestionCandidateAttribute {
    /// The normalized key of the filter (e.g., "PRICE_MIN").
    pub key: String,
    /// User-visible label for the filter (e.g., "Minimum Price").
    pub label: Vec<u16>,
    /// The resolved value of the filter (e.g., "2" or "LGA").
    pub value: Vec<u16>,
}

impl FilterSuggestionCandidateAttribute {
    /// The C++ constructor. `value` is empty by default.
    pub fn new(key: String, label: Vec<u16>, value: Vec<u16>) -> Self {
        Self { key, label, value }
    }

    /// `FilterSuggestionCandidateAttribute::ToString`.
    pub fn to_string_repr(&self) -> String {
        format!(
            "FilterSuggestionCandidateAttribute(key={}, label={}, value={})",
            self.key,
            String::from_utf16_lossy(&self.label),
            String::from_utf16_lossy(&self.value)
        )
    }
}

/// `multistep_filter::FilterSuggestionCandidate`: a filter suggestion that the
/// server generated. It holds what the UI shows, and the URL to navigate to
/// when the suggestion is applied.
#[derive(Clone, Debug)]
pub struct FilterSuggestionCandidate {
    /// ID of the filter annotation which was used to generate this suggestion
    /// candidate.
    pub filter_annotation_id: Uuid,
    /// The URL to navigate to when the suggestion is applied.
    pub navigation_url: GURL,
    /// Attributes applied to this suggestion.
    pub attributes: Vec<FilterSuggestionCandidateAttribute>,
    /// The short cue string to display in the Omnibox.
    pub short_text: Vec<u16>,
    /// The detailed cue string to display.
    pub detailed_text: Vec<u16>,
}

impl FilterSuggestionCandidate {
    /// The C++ constructor. The two texts are empty by default.
    pub fn new(
        filter_annotation_id: Uuid,
        navigation_url: GURL,
        attributes: Vec<FilterSuggestionCandidateAttribute>,
        short_text: Vec<u16>,
        detailed_text: Vec<u16>,
    ) -> Self {
        Self {
            filter_annotation_id,
            navigation_url,
            attributes,
            short_text,
            detailed_text,
        }
    }

    /// `FilterSuggestionCandidate::ToString`. The empty texts are left out.
    pub fn to_string_repr(&self) -> String {
        let attribute_strings: Vec<String> = self
            .attributes
            .iter()
            .map(FilterSuggestionCandidateAttribute::to_string_repr)
            .collect();
        let short_text_suffix = if self.short_text.is_empty() {
            String::new()
        } else {
            format!(
                ", short_text={}",
                String::from_utf16_lossy(&self.short_text)
            )
        };
        let detailed_text_suffix = if self.detailed_text.is_empty() {
            String::new()
        } else {
            format!(
                ", detailed_text={}",
                String::from_utf16_lossy(&self.detailed_text)
            )
        };
        // The canonical spec of a GURL is ASCII.
        let spec = String::from_utf8_lossy(self.navigation_url.spec());
        format!(
            "FilterSuggestionCandidate(filter_annotation_id={}, navigation_url={}, attributes=[{}]{}{})",
            self.filter_annotation_id.as_lowercase_string(),
            spec,
            attribute_strings.join(", "),
            short_text_suffix,
            detailed_text_suffix
        )
    }
}

/// `operator==` of the C++ struct, which compares the GURL by its spec.
impl PartialEq for FilterSuggestionCandidate {
    fn eq(&self, other: &Self) -> bool {
        self.filter_annotation_id == other.filter_annotation_id
            && self.navigation_url.spec() == other.navigation_url.spec()
            && self.attributes == other.attributes
            && self.short_text == other.short_text
            && self.detailed_text == other.detailed_text
    }
}

impl Eq for FilterSuggestionCandidate {}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn attribute(key: &str, label: &str, value: &str) -> FilterSuggestionCandidateAttribute {
        FilterSuggestionCandidateAttribute::new(key.to_owned(), utf16(label), utf16(value))
    }

    #[test]
    fn attribute_to_string() {
        let attr = attribute("PRICE_MIN", "Minimum Price", "2");
        assert_eq!(
            "FilterSuggestionCandidateAttribute(key=PRICE_MIN, label=Minimum Price, value=2)",
            attr.to_string_repr()
        );
    }

    #[test]
    fn attribute_to_string_with_empty_value() {
        let attr = FilterSuggestionCandidateAttribute::new(
            "AIRPORT".to_owned(),
            utf16("Airport"),
            Vec::new(),
        );
        assert_eq!(
            "FilterSuggestionCandidateAttribute(key=AIRPORT, label=Airport, value=)",
            attr.to_string_repr()
        );
    }

    #[test]
    fn attribute_to_string_replaces_unpaired_surrogates() {
        let attr = FilterSuggestionCandidateAttribute::new(
            "K".to_owned(),
            vec![0x61, 0xd800, 0x62],
            Vec::new(),
        );
        assert_eq!(
            "FilterSuggestionCandidateAttribute(key=K, label=a\u{fffd}b, value=)",
            attr.to_string_repr()
        );
    }

    #[test]
    fn candidate_to_string_without_texts() {
        let candidate = FilterSuggestionCandidate::new(
            Uuid::from_lowercase_string("0f8e2b3c-1a2b-4c5d-8e9f-0123456789ab"),
            gurl("https://example.com/search?q=flights"),
            vec![attribute("PRICE_MIN", "Minimum Price", "2")],
            Vec::new(),
            Vec::new(),
        );
        assert_eq!(
            "FilterSuggestionCandidate(filter_annotation_id=0f8e2b3c-1a2b-4c5d-8e9f-0123456789ab, \
             navigation_url=https://example.com/search?q=flights, \
             attributes=[FilterSuggestionCandidateAttribute(key=PRICE_MIN, label=Minimum Price, value=2)])",
            candidate.to_string_repr()
        );
    }

    #[test]
    fn candidate_to_string_with_texts_and_two_attributes() {
        let candidate = FilterSuggestionCandidate::new(
            Uuid::from_lowercase_string("00000000-0000-4000-8000-000000000001"),
            gurl("https://example.com/"),
            vec![
                attribute("A", "First", "1"),
                attribute("B", "Second", "LGA"),
            ],
            utf16("Short"),
            utf16("Detailed"),
        );
        assert_eq!(
            "FilterSuggestionCandidate(filter_annotation_id=00000000-0000-4000-8000-000000000001, \
             navigation_url=https://example.com/, \
             attributes=[FilterSuggestionCandidateAttribute(key=A, label=First, value=1), \
             FilterSuggestionCandidateAttribute(key=B, label=Second, value=LGA)], \
             short_text=Short, detailed_text=Detailed)",
            candidate.to_string_repr()
        );
    }

    #[test]
    fn candidate_to_string_with_only_short_text() {
        let candidate = FilterSuggestionCandidate::new(
            Uuid::default(),
            gurl("https://example.com/"),
            Vec::new(),
            utf16("Only short"),
            Vec::new(),
        );
        assert_eq!(
            "FilterSuggestionCandidate(filter_annotation_id=, navigation_url=https://example.com/, attributes=[], short_text=Only short)",
            candidate.to_string_repr()
        );
    }

    #[test]
    fn equality_compares_every_field() {
        let make = || {
            FilterSuggestionCandidate::new(
                Uuid::from_lowercase_string("00000000-0000-4000-8000-000000000002"),
                gurl("https://example.com/"),
                vec![attribute("A", "L", "V")],
                utf16("s"),
                utf16("d"),
            )
        };
        assert_eq!(make(), make());

        let mut other = make();
        other.navigation_url = gurl("https://example.org/");
        assert_ne!(make(), other);

        let mut other = make();
        other.detailed_text = utf16("x");
        assert_ne!(make(), other);
    }
}
