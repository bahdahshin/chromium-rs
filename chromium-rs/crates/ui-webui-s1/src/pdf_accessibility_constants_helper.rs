// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdf_accessibility_constants_helper.{h,cc}`.

use chromium_mojom::ui::accessibility::ax_enums::Role;

use crate::pdf_accessibility_constants::*;

/// The accessibility role of each tag type that maps to one. Tag types that are
/// not in this table (`None` and `Unknown`) map to `kGenericContainer`.
const AX_ROLE_FROM_PDF_TAG_TYPE_MAP: &[(PdfTagType, Role)] = &[
    (PdfTagType::Document, Role::kDocument),
    (PdfTagType::Part, Role::kDocPart),
    (PdfTagType::Art, Role::kArticle),
    (PdfTagType::Sect, Role::kSection),
    (PdfTagType::Div, Role::kGenericContainer),
    (PdfTagType::BlockQuote, Role::kBlockquote),
    (PdfTagType::Caption, Role::kCaption),
    (PdfTagType::Toc, Role::kDocToc),
    (PdfTagType::Toci, Role::kListItem),
    (PdfTagType::Index, Role::kDocIndex),
    (PdfTagType::NonStruct, Role::kGenericContainer),
    (PdfTagType::P, Role::kParagraph),
    // All heading types map to kHeading role.
    (PdfTagType::H, Role::kHeading),
    (PdfTagType::H1, Role::kHeading),
    (PdfTagType::H2, Role::kHeading),
    (PdfTagType::H3, Role::kHeading),
    (PdfTagType::H4, Role::kHeading),
    (PdfTagType::H5, Role::kHeading),
    (PdfTagType::H6, Role::kHeading),
    (PdfTagType::L, Role::kList),
    (PdfTagType::Li, Role::kListItem),
    (PdfTagType::Lbl, Role::kListMarker),
    // LBody is presentational, maps to kNone.
    (PdfTagType::LBody, Role::kNone),
    (PdfTagType::Table, Role::kTable),
    (PdfTagType::Tr, Role::kRow),
    (PdfTagType::Th, Role::kRowHeader),
    (PdfTagType::Thead, Role::kRowGroup),
    (PdfTagType::Tbody, Role::kRowGroup),
    (PdfTagType::Tfoot, Role::kRowGroup),
    (PdfTagType::Td, Role::kCell),
    (PdfTagType::Span, Role::kStaticText),
    (PdfTagType::Link, Role::kLink),
    (PdfTagType::Ruby, Role::kRuby),
    (PdfTagType::Rt, Role::kRubyAnnotation),
    (PdfTagType::Figure, Role::kFigure),
    (PdfTagType::Formula, Role::kMath),
    (PdfTagType::Form, Role::kForm),
];

/// The PDF structure type name of each tag type, in the order of the C++ map.
/// The empty name maps to `None`.
const STRING_TO_PDF_TAG_TYPE_MAP: &[(&str, PdfTagType)] = &[
    ("", PdfTagType::None),
    (PDF_STRUCTURE_TYPE_DOCUMENT, PdfTagType::Document),
    (PDF_STRUCTURE_TYPE_PART, PdfTagType::Part),
    (PDF_STRUCTURE_TYPE_ARTICLE, PdfTagType::Art),
    (PDF_STRUCTURE_TYPE_SECT, PdfTagType::Sect),
    (PDF_STRUCTURE_TYPE_DIV, PdfTagType::Div),
    (PDF_STRUCTURE_TYPE_BLOCK_QUOTE, PdfTagType::BlockQuote),
    (PDF_STRUCTURE_TYPE_CAPTION, PdfTagType::Caption),
    (PDF_STRUCTURE_TYPE_TOC, PdfTagType::Toc),
    (PDF_STRUCTURE_TYPE_TOCI, PdfTagType::Toci),
    (PDF_STRUCTURE_TYPE_INDEX, PdfTagType::Index),
    (PDF_STRUCTURE_TYPE_NON_STRUCT, PdfTagType::NonStruct),
    (PDF_STRUCTURE_TYPE_PARAGRAPH, PdfTagType::P),
    (PDF_STRUCTURE_TYPE_HEADING, PdfTagType::H),
    (PDF_STRUCTURE_TYPE_H1, PdfTagType::H1),
    (PDF_STRUCTURE_TYPE_H2, PdfTagType::H2),
    (PDF_STRUCTURE_TYPE_H3, PdfTagType::H3),
    (PDF_STRUCTURE_TYPE_H4, PdfTagType::H4),
    (PDF_STRUCTURE_TYPE_H5, PdfTagType::H5),
    (PDF_STRUCTURE_TYPE_H6, PdfTagType::H6),
    (PDF_STRUCTURE_TYPE_LIST, PdfTagType::L),
    (PDF_STRUCTURE_TYPE_LIST_ITEM_BODY, PdfTagType::Li),
    (PDF_STRUCTURE_TYPE_LIST_ITEM_LABEL, PdfTagType::Lbl),
    (PDF_STRUCTURE_TYPE_LIST_BODY, PdfTagType::LBody),
    (PDF_STRUCTURE_TYPE_TABLE, PdfTagType::Table),
    (PDF_STRUCTURE_TYPE_TABLE_ROW, PdfTagType::Tr),
    (PDF_STRUCTURE_TYPE_TABLE_HEADER, PdfTagType::Th),
    (PDF_STRUCTURE_TYPE_TABLE_HEAD, PdfTagType::Thead),
    (PDF_STRUCTURE_TYPE_TABLE_BODY, PdfTagType::Tbody),
    (PDF_STRUCTURE_TYPE_TABLE_FOOT, PdfTagType::Tfoot),
    (PDF_STRUCTURE_TYPE_TABLE_CELL, PdfTagType::Td),
    (PDF_STRUCTURE_TYPE_SPAN, PdfTagType::Span),
    (PDF_STRUCTURE_TYPE_LINK, PdfTagType::Link),
    (PDF_STRUCTURE_TYPE_RUBY, PdfTagType::Ruby),
    (PDF_STRUCTURE_TYPE_RUBY_TEXT, PdfTagType::Rt),
    (PDF_STRUCTURE_TYPE_FIGURE, PdfTagType::Figure),
    (PDF_STRUCTURE_TYPE_FORMULA, PdfTagType::Formula),
    (PDF_STRUCTURE_TYPE_FORM, PdfTagType::Form),
];

/// Returns the accessibility role of `tag_type`. Tag types without a role
/// (`None`, `Unknown`) give `kGenericContainer`.
pub fn ax_role_from_pdf_tag_type(tag_type: PdfTagType) -> Role {
    AX_ROLE_FROM_PDF_TAG_TYPE_MAP
        .iter()
        .find(|(tag, _)| *tag == tag_type)
        .map(|(_, role)| *role)
        .unwrap_or(Role::kGenericContainer)
}

/// The table from PDF structure type names to tag types.
pub fn get_pdf_tag_type_map() -> &'static [(&'static str, PdfTagType)] {
    STRING_TO_PDF_TAG_TYPE_MAP
}

/// Returns the tag type of a PDF structure type name, or `Unknown` if the name
/// is not one of them.
pub fn pdf_tag_type_from_string(tag_type: &str) -> PdfTagType {
    STRING_TO_PDF_TAG_TYPE_MAP
        .iter()
        .find(|(name, _)| *name == tag_type)
        .map(|(_, tag)| *tag)
        .unwrap_or(PdfTagType::Unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_map_has_one_entry_per_tag_type_plus_empty_name() {
        // The C++ static_assert: one entry per tag type before kUnknown.
        assert_eq!(get_pdf_tag_type_map().len(), 38);
        assert_eq!(
            get_pdf_tag_type_map().first(),
            Some(&("", PdfTagType::None))
        );
    }

    #[test]
    fn pdf_tag_type_from_string_maps_known_names() {
        assert_eq!(pdf_tag_type_from_string(""), PdfTagType::None);
        assert_eq!(pdf_tag_type_from_string("Document"), PdfTagType::Document);
        assert_eq!(pdf_tag_type_from_string("Art"), PdfTagType::Art);
        assert_eq!(pdf_tag_type_from_string("TOCI"), PdfTagType::Toci);
        assert_eq!(pdf_tag_type_from_string("LBody"), PdfTagType::LBody);
        assert_eq!(pdf_tag_type_from_string("RT"), PdfTagType::Rt);
        assert_eq!(pdf_tag_type_from_string("Form"), PdfTagType::Form);
    }

    #[test]
    fn pdf_tag_type_from_string_is_case_sensitive_and_rejects_others() {
        assert_eq!(pdf_tag_type_from_string("document"), PdfTagType::Unknown);
        assert_eq!(pdf_tag_type_from_string("Aside"), PdfTagType::Unknown);
        assert_eq!(pdf_tag_type_from_string("Em"), PdfTagType::Unknown);
        assert_eq!(pdf_tag_type_from_string("Strong"), PdfTagType::Unknown);
        assert_eq!(pdf_tag_type_from_string("H7"), PdfTagType::Unknown);
    }

    #[test]
    fn every_name_in_the_map_round_trips() {
        for (name, tag) in get_pdf_tag_type_map() {
            assert_eq!(pdf_tag_type_from_string(name), *tag);
        }
    }

    #[test]
    fn roles_of_tags() {
        assert_eq!(
            ax_role_from_pdf_tag_type(PdfTagType::Document),
            Role::kDocument
        );
        assert_eq!(ax_role_from_pdf_tag_type(PdfTagType::Part), Role::kDocPart);
        assert_eq!(
            ax_role_from_pdf_tag_type(PdfTagType::Div),
            Role::kGenericContainer
        );
        assert_eq!(ax_role_from_pdf_tag_type(PdfTagType::H3), Role::kHeading);
        assert_eq!(ax_role_from_pdf_tag_type(PdfTagType::Toci), Role::kListItem);
        assert_eq!(ax_role_from_pdf_tag_type(PdfTagType::LBody), Role::kNone);
        assert_eq!(
            ax_role_from_pdf_tag_type(PdfTagType::Thead),
            Role::kRowGroup
        );
        assert_eq!(
            ax_role_from_pdf_tag_type(PdfTagType::Span),
            Role::kStaticText
        );
        assert_eq!(ax_role_from_pdf_tag_type(PdfTagType::Formula), Role::kMath);
        assert_eq!(
            ax_role_from_pdf_tag_type(PdfTagType::Rt),
            Role::kRubyAnnotation
        );
        assert_eq!(ax_role_from_pdf_tag_type(PdfTagType::Form), Role::kForm);
    }

    #[test]
    fn tags_without_role_are_generic_containers() {
        assert_eq!(
            ax_role_from_pdf_tag_type(PdfTagType::None),
            Role::kGenericContainer
        );
        assert_eq!(
            ax_role_from_pdf_tag_type(PdfTagType::Unknown),
            Role::kGenericContainer
        );
    }

    #[test]
    fn every_tag_of_the_string_map_has_a_role_entry_except_none() {
        for (_, tag) in get_pdf_tag_type_map() {
            let in_role_map = AX_ROLE_FROM_PDF_TAG_TYPE_MAP.iter().any(|(t, _)| t == tag);
            assert_eq!(in_role_map, *tag != PdfTagType::None, "{tag:?}");
        }
    }
}
