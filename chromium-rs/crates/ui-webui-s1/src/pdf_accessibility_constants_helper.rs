// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdf_accessibility_constants_helper.{h,cc}`.

use crate::pdf_accessibility_constants::*;

/// The accessibility roles that the PDF tags map to. This stands for the
/// `ax::mojom::Role` values of `ui/accessibility/ax_enums.mojom-shared.h`, of
/// which only these are used here. Their numeric values are not compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AxRole {
    Document,
    DocPart,
    Article,
    Section,
    GenericContainer,
    Blockquote,
    Caption,
    DocToc,
    ListItem,
    DocIndex,
    Paragraph,
    Heading,
    List,
    ListMarker,
    None,
    Table,
    Row,
    RowHeader,
    RowGroup,
    Cell,
    StaticText,
    Link,
    Ruby,
    RubyAnnotation,
    Figure,
    Math,
    Form,
}

/// The accessibility role of each tag type that maps to one. Tag types that are
/// not in this table (`None` and `Unknown`) map to `GenericContainer`.
const AX_ROLE_FROM_PDF_TAG_TYPE_MAP: &[(PdfTagType, AxRole)] = &[
    (PdfTagType::Document, AxRole::Document),
    (PdfTagType::Part, AxRole::DocPart),
    (PdfTagType::Art, AxRole::Article),
    (PdfTagType::Sect, AxRole::Section),
    (PdfTagType::Div, AxRole::GenericContainer),
    (PdfTagType::BlockQuote, AxRole::Blockquote),
    (PdfTagType::Caption, AxRole::Caption),
    (PdfTagType::Toc, AxRole::DocToc),
    (PdfTagType::Toci, AxRole::ListItem),
    (PdfTagType::Index, AxRole::DocIndex),
    (PdfTagType::NonStruct, AxRole::GenericContainer),
    (PdfTagType::P, AxRole::Paragraph),
    // All heading types map to the heading role.
    (PdfTagType::H, AxRole::Heading),
    (PdfTagType::H1, AxRole::Heading),
    (PdfTagType::H2, AxRole::Heading),
    (PdfTagType::H3, AxRole::Heading),
    (PdfTagType::H4, AxRole::Heading),
    (PdfTagType::H5, AxRole::Heading),
    (PdfTagType::H6, AxRole::Heading),
    (PdfTagType::L, AxRole::List),
    (PdfTagType::Li, AxRole::ListItem),
    (PdfTagType::Lbl, AxRole::ListMarker),
    // LBody is presentational, maps to the none role.
    (PdfTagType::LBody, AxRole::None),
    (PdfTagType::Table, AxRole::Table),
    (PdfTagType::Tr, AxRole::Row),
    (PdfTagType::Th, AxRole::RowHeader),
    (PdfTagType::Thead, AxRole::RowGroup),
    (PdfTagType::Tbody, AxRole::RowGroup),
    (PdfTagType::Tfoot, AxRole::RowGroup),
    (PdfTagType::Td, AxRole::Cell),
    (PdfTagType::Span, AxRole::StaticText),
    (PdfTagType::Link, AxRole::Link),
    (PdfTagType::Ruby, AxRole::Ruby),
    (PdfTagType::Rt, AxRole::RubyAnnotation),
    (PdfTagType::Figure, AxRole::Figure),
    (PdfTagType::Formula, AxRole::Math),
    (PdfTagType::Form, AxRole::Form),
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
/// (`None`, `Unknown`) give `GenericContainer`.
pub fn ax_role_from_pdf_tag_type(tag_type: PdfTagType) -> AxRole {
    AX_ROLE_FROM_PDF_TAG_TYPE_MAP
        .iter()
        .find(|(tag, _)| *tag == tag_type)
        .map(|(_, role)| *role)
        .unwrap_or(AxRole::GenericContainer)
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
            AxRole::Document
        );
        assert_eq!(ax_role_from_pdf_tag_type(PdfTagType::Part), AxRole::DocPart);
        assert_eq!(
            ax_role_from_pdf_tag_type(PdfTagType::Div),
            AxRole::GenericContainer
        );
        assert_eq!(ax_role_from_pdf_tag_type(PdfTagType::H3), AxRole::Heading);
        assert_eq!(
            ax_role_from_pdf_tag_type(PdfTagType::Toci),
            AxRole::ListItem
        );
        assert_eq!(ax_role_from_pdf_tag_type(PdfTagType::LBody), AxRole::None);
        assert_eq!(
            ax_role_from_pdf_tag_type(PdfTagType::Thead),
            AxRole::RowGroup
        );
        assert_eq!(
            ax_role_from_pdf_tag_type(PdfTagType::Span),
            AxRole::StaticText
        );
        assert_eq!(ax_role_from_pdf_tag_type(PdfTagType::Formula), AxRole::Math);
        assert_eq!(ax_role_from_pdf_tag_type(PdfTagType::Form), AxRole::Form);
    }

    #[test]
    fn tags_without_role_are_generic_containers() {
        assert_eq!(
            ax_role_from_pdf_tag_type(PdfTagType::None),
            AxRole::GenericContainer
        );
        assert_eq!(
            ax_role_from_pdf_tag_type(PdfTagType::Unknown),
            AxRole::GenericContainer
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
