// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/local_search_service/public/mojom/types_mojom_traits.h`
//! and `.cc`.
//!
//! The C++ traits are used by the generated bindings to convert between the
//! mojom types and the C++ types. The generated Rust mojom types already hold
//! decoded values, so the `Read` functions here take a decoded mojom value and
//! return the C++ type. The `ToMojom` functions and the getters of the C++
//! traits are the functions `to_mojom` and the `*_to_mojom` ones.
//!
//! Two differences follow from the Rust types:
//!
//! - The mojom `content` is a `String`, which is valid UTF-8. The C++ type is a
//!   `std::u16string`, and `from_mojom` converts it with `encode_utf16`, which
//!   is lossless. `to_mojom` converts back with `String::from_utf16_lossy`, so an
//!   unpaired surrogate becomes U+FFFD, since a mojom string cannot hold one.
//! - `base::i18n::GetLanguageTagFromString` is not in a crate of this slice.
//!   The caller gives it as `language_tag_from_string`, which returns the
//!   canonical tag or None.

use ash_local_search_service_1::shared_structs::Result as SearchResult;
use ash_local_search_service_1::shared_structs::{
    Backend, Content, Data, IndexId, Position, ResponseStatus, SearchParams,
};
use chromium_mojom::chromeos::ash::components::local_search_service::public::mojom::local_search_service as mojom_service;
use chromium_mojom::chromeos::ash::components::local_search_service::public::mojom::types as mojom_types;

/// `EnumTraits<mojom::IndexId, IndexId>::ToMojom`.
pub fn index_id_to_mojom(input: IndexId) -> mojom_service::IndexId {
    match input {
        IndexId::CrosSettings => mojom_service::IndexId::kCrosSettings,
        IndexId::HelpApp => mojom_service::IndexId::kHelpApp,
        IndexId::HelpAppLauncher => mojom_service::IndexId::kHelpAppLauncher,
        IndexId::Personalization => mojom_service::IndexId::kPersonalization,
        IndexId::ShortcutsApp => mojom_service::IndexId::kShortcutsApp,
    }
}

/// `EnumTraits<mojom::IndexId, IndexId>::FromMojom`.
pub fn index_id_from_mojom(input: mojom_service::IndexId) -> IndexId {
    match input {
        mojom_service::IndexId::kCrosSettings => IndexId::CrosSettings,
        mojom_service::IndexId::kHelpApp => IndexId::HelpApp,
        mojom_service::IndexId::kHelpAppLauncher => IndexId::HelpAppLauncher,
        mojom_service::IndexId::kPersonalization => IndexId::Personalization,
        mojom_service::IndexId::kShortcutsApp => IndexId::ShortcutsApp,
    }
}

/// `EnumTraits<mojom::Backend, Backend>::ToMojom`.
pub fn backend_to_mojom(input: Backend) -> mojom_service::Backend {
    match input {
        Backend::LinearMap => mojom_service::Backend::kLinearMap,
        Backend::InvertedIndex => mojom_service::Backend::kInvertedIndex,
    }
}

/// `EnumTraits<mojom::Backend, Backend>::FromMojom`.
pub fn backend_from_mojom(input: mojom_service::Backend) -> Backend {
    match input {
        mojom_service::Backend::kLinearMap => Backend::LinearMap,
        mojom_service::Backend::kInvertedIndex => Backend::InvertedIndex,
    }
}

/// `EnumTraits<mojom::ResponseStatus, ResponseStatus>::ToMojom`.
pub fn response_status_to_mojom(input: ResponseStatus) -> mojom_types::ResponseStatus {
    match input {
        ResponseStatus::UnknownError => mojom_types::ResponseStatus::kUnknownError,
        ResponseStatus::Success => mojom_types::ResponseStatus::kSuccess,
        ResponseStatus::EmptyQuery => mojom_types::ResponseStatus::kEmptyQuery,
        ResponseStatus::EmptyIndex => mojom_types::ResponseStatus::kEmptyIndex,
    }
}

/// `EnumTraits<mojom::ResponseStatus, ResponseStatus>::FromMojom`.
pub fn response_status_from_mojom(input: mojom_types::ResponseStatus) -> ResponseStatus {
    match input {
        mojom_types::ResponseStatus::kUnknownError => ResponseStatus::UnknownError,
        mojom_types::ResponseStatus::kSuccess => ResponseStatus::Success,
        mojom_types::ResponseStatus::kEmptyQuery => ResponseStatus::EmptyQuery,
        mojom_types::ResponseStatus::kEmptyIndex => ResponseStatus::EmptyIndex,
    }
}

/// `StructTraits<mojom::ContentDataView, Content>::Read`.
pub fn content_from_mojom(data: mojom_types::Content) -> Content {
    let utf16: Vec<u16> = data.content.encode_utf16().collect();
    Content::new(data.id, utf16, data.weight)
}

/// `StructTraits<mojom::ContentDataView, Content>` getters, with the conversion
/// of the content back to UTF-8 (see the module comment).
pub fn content_to_mojom(input: &Content) -> mojom_types::Content {
    mojom_types::Content {
        id: input.id.clone(),
        content: String::from_utf16_lossy(&input.content),
        weight: input.weight,
    }
}

/// `StructTraits<mojom::DataDataView, Data>::Read`.
///
/// An empty or malformed locale is mapped to an unset locale (the system locale
/// is used) instead of failing, because clients may forward arbitrary locale
/// strings, for example from the Help App. `language_tag_from_string` gives the
/// canonical tag, or None for a tag that is not valid.
pub fn data_from_mojom(
    data: mojom_types::Data,
    language_tag_from_string: impl Fn(&str) -> Option<String>,
) -> Data {
    let contents: Vec<Content> = data.contents.into_iter().map(content_from_mojom).collect();
    let locale = language_tag_from_string(&data.locale);
    Data::new(data.id, contents, locale)
}

/// `StructTraits<mojom::DataDataView, Data>` getters. An unset locale is sent
/// as an empty string.
pub fn data_to_mojom(input: &Data) -> mojom_types::Data {
    mojom_types::Data {
        id: input.id.clone(),
        contents: input.contents.iter().map(content_to_mojom).collect(),
        locale: input.locale.clone().unwrap_or_default(),
    }
}

/// `StructTraits<mojom::SearchParamsDataView, SearchParams>::Read`.
pub fn search_params_from_mojom(data: mojom_types::SearchParams) -> SearchParams {
    SearchParams {
        relevance_threshold: data.relevance_threshold,
        prefix_threshold: data.prefix_threshold,
        fuzzy_threshold: data.fuzzy_threshold,
    }
}

/// `StructTraits<mojom::SearchParamsDataView, SearchParams>` getters.
pub fn search_params_to_mojom(input: &SearchParams) -> mojom_types::SearchParams {
    mojom_types::SearchParams {
        relevance_threshold: input.relevance_threshold,
        prefix_threshold: input.prefix_threshold,
        fuzzy_threshold: input.fuzzy_threshold,
    }
}

/// `StructTraits<mojom::PositionDataView, Position>::Read`.
pub fn position_from_mojom(data: mojom_types::Position) -> Position {
    Position::new(data.content_id, data.start, data.length)
}

/// `StructTraits<mojom::PositionDataView, Position>` getters.
pub fn position_to_mojom(input: &Position) -> mojom_types::Position {
    mojom_types::Position {
        content_id: input.content_id.clone(),
        start: input.start,
        length: input.length,
    }
}

/// `StructTraits<mojom::ResultDataView, Result>::Read`.
pub fn result_from_mojom(data: mojom_types::Result) -> SearchResult {
    let positions: Vec<Position> = data
        .positions
        .into_iter()
        .map(position_from_mojom)
        .collect();
    SearchResult::new(data.id, data.score, positions)
}

/// `StructTraits<mojom::ResultDataView, Result>` getters.
pub fn result_to_mojom(input: &SearchResult) -> mojom_types::Result {
    mojom_types::Result {
        id: input.id.clone(),
        score: input.score,
        positions: input.positions.iter().map(position_to_mojom).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The C++ test serializes with `mojo::test::SerializeAndDeserialize`. Here
    /// the round trip is the conversion to the mojom type and back.
    /// `canonical_locale` stands for `base::i18n::GetLanguageTagFromString`:
    /// "en_us" is "en-US", "en" stays "en", and a malformed tag is None.
    fn canonical_locale(tag: &str) -> Option<String> {
        match tag {
            "en" => Some("en".to_string()),
            "en_us" | "en-US" => Some("en-US".to_string()),
            _ => None,
        }
    }

    fn contents() -> Vec<Content> {
        vec![
            Content::new("id1", "contents1".encode_utf16().collect(), 0.1),
            Content::new("id2", "contents2".encode_utf16().collect(), 0.2),
        ]
    }

    /// The round trip of `Data` through the mojom type.
    fn round_trip_data(input: &Data) -> Data {
        data_from_mojom(data_to_mojom(input), canonical_locale)
    }

    #[test]
    fn content_traits() {
        let input = Content::new("id", "content".encode_utf16().collect(), 0.3);
        let output = content_from_mojom(content_to_mojom(&input));
        assert_eq!(input.id, output.id);
        assert_eq!(input.content, output.content);
        assert_eq!(input.weight, output.weight);
    }

    #[test]
    fn data_traits() {
        // Empty locale.
        let input = Data::new("id", contents(), None);
        let output = round_trip_data(&input);
        assert_eq!(input.id, output.id);
        assert_eq!(input.contents, output.contents);
        assert_eq!(input.locale, output.locale);

        // Non-empty locale.
        let input = Data::new("id", contents(), Some("en".to_string()));
        let output = round_trip_data(&input);
        assert_eq!(input.id, output.id);
        assert_eq!(input.contents, output.contents);
        assert_eq!(input.locale, output.locale);

        // Non-canonical locale string is normalized.
        let mojom = mojom_types::Data {
            id: "id".to_string(),
            contents: data_to_mojom(&Data::new("id", contents(), None)).contents,
            locale: "en_us".to_string(),
        };
        let output = data_from_mojom(mojom, canonical_locale);
        assert_eq!(output.locale, Some("en-US".to_string()));

        // Malformed locale string is treated as an unset locale.
        let mojom = mojom_types::Data {
            id: "id".to_string(),
            contents: data_to_mojom(&Data::new("id", contents(), None)).contents,
            locale: "invalid---tag".to_string(),
        };
        let output = data_from_mojom(mojom.clone(), canonical_locale);
        assert_eq!(mojom.id, output.id);
        assert_eq!(output.locale, None);
    }

    #[test]
    fn search_params_traits() {
        let input = SearchParams {
            relevance_threshold: 0.1,
            prefix_threshold: 0.2,
            fuzzy_threshold: 0.3,
        };
        let output = search_params_from_mojom(search_params_to_mojom(&input));
        assert_eq!(input, output);
    }

    #[test]
    fn position_traits() {
        let input = Position::new("content_id", 12, 7);
        let output = position_from_mojom(position_to_mojom(&input));
        assert_eq!(input.content_id, output.content_id);
        assert_eq!(input.start, output.start);
        assert_eq!(input.length, output.length);
    }

    #[test]
    fn result_traits() {
        let input = SearchResult::new(
            "id",
            1.3,
            vec![Position::new("id1", 1, 1), Position::new("id2", 2, 2)],
        );
        let output = result_from_mojom(result_to_mojom(&input));
        assert_eq!(input.id, output.id);
        assert_eq!(input.score, output.score);
        assert_eq!(input.positions, output.positions);
    }

    #[test]
    fn enum_conversions_round_trip() {
        for id in [
            IndexId::CrosSettings,
            IndexId::HelpApp,
            IndexId::HelpAppLauncher,
            IndexId::Personalization,
            IndexId::ShortcutsApp,
        ] {
            assert_eq!(index_id_from_mojom(index_id_to_mojom(id)), id);
        }
        for backend in [Backend::LinearMap, Backend::InvertedIndex] {
            assert_eq!(backend_from_mojom(backend_to_mojom(backend)), backend);
        }
        for status in [
            ResponseStatus::UnknownError,
            ResponseStatus::Success,
            ResponseStatus::EmptyQuery,
            ResponseStatus::EmptyIndex,
        ] {
            assert_eq!(
                response_status_from_mojom(response_status_to_mojom(status)),
                status
            );
        }
    }

    #[test]
    fn content_round_trips_through_utf16() {
        let mojom = mojom_types::Content {
            id: "x".to_string(),
            content: "日本語".to_string(),
            weight: 0.5,
        };
        let content = content_from_mojom(mojom.clone());
        assert_eq!(content_to_mojom(&content), mojom);
    }
}
