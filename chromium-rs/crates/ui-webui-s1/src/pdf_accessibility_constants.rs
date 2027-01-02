// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdf_accessibility_constants.h`: the PDF structure type names,
//! attribute names and values, and the `PdfTagType` enum.

/// Names of PDF structure types, attributes and values, as the PDF spec writes them.
pub const PDF_STRUCTURE_TYPE_DOCUMENT: &str = "Document";
pub const PDF_STRUCTURE_TYPE_PART: &str = "Part";
pub const PDF_STRUCTURE_TYPE_ARTICLE: &str = "Art";
pub const PDF_STRUCTURE_TYPE_SECT: &str = "Sect";
pub const PDF_STRUCTURE_TYPE_DIV: &str = "Div";
pub const PDF_STRUCTURE_TYPE_BLOCK_QUOTE: &str = "BlockQuote";
pub const PDF_STRUCTURE_TYPE_CAPTION: &str = "Caption";
pub const PDF_STRUCTURE_TYPE_TOC: &str = "TOC";
pub const PDF_STRUCTURE_TYPE_TOCI: &str = "TOCI";
pub const PDF_STRUCTURE_TYPE_INDEX: &str = "Index";
pub const PDF_STRUCTURE_TYPE_NON_STRUCT: &str = "NonStruct";
pub const PDF_STRUCTURE_TYPE_HEADING: &str = "H";
pub const PDF_STRUCTURE_TYPE_H1: &str = "H1";
pub const PDF_STRUCTURE_TYPE_H2: &str = "H2";
pub const PDF_STRUCTURE_TYPE_H3: &str = "H3";
pub const PDF_STRUCTURE_TYPE_H4: &str = "H4";
pub const PDF_STRUCTURE_TYPE_H5: &str = "H5";
pub const PDF_STRUCTURE_TYPE_H6: &str = "H6";
pub const PDF_STRUCTURE_TYPE_PARAGRAPH: &str = "P";
pub const PDF_STRUCTURE_TYPE_LIST: &str = "L";
pub const PDF_STRUCTURE_TYPE_LIST_ITEM_BODY: &str = "LI";
pub const PDF_STRUCTURE_TYPE_LIST_ITEM_LABEL: &str = "Lbl";
pub const PDF_STRUCTURE_TYPE_LIST_BODY: &str = "LBody";
pub const PDF_STRUCTURE_TYPE_TABLE: &str = "Table";
pub const PDF_STRUCTURE_TYPE_TABLE_ROW: &str = "TR";
pub const PDF_STRUCTURE_TYPE_TABLE_HEADER: &str = "TH";
pub const PDF_STRUCTURE_TYPE_TABLE_CELL: &str = "TD";
pub const PDF_STRUCTURE_TYPE_TABLE_HEAD: &str = "THead";
pub const PDF_STRUCTURE_TYPE_TABLE_BODY: &str = "TBody";
pub const PDF_STRUCTURE_TYPE_TABLE_FOOT: &str = "TFoot";
pub const PDF_STRUCTURE_TYPE_SPAN: &str = "Span";
pub const PDF_STRUCTURE_TYPE_LINK: &str = "Link";
pub const PDF_STRUCTURE_TYPE_CODE: &str = "Code";
pub const PDF_STRUCTURE_TYPE_RUBY: &str = "Ruby";
pub const PDF_STRUCTURE_TYPE_RUBY_TEXT: &str = "RT";
pub const PDF_STRUCTURE_TYPE_FIGURE: &str = "Figure";
pub const PDF_STRUCTURE_TYPE_FORMULA: &str = "Formula";
pub const PDF_STRUCTURE_TYPE_FORM: &str = "Form";
pub const PDF_LIST_ATTRIBUTE_OWNER: &str = "List";
pub const PDF_PRINT_FIELD_ATTRIBUTE_OWNER: &str = "PrintField";
pub const PDF_TABLE_ATTRIBUTE_OWNER: &str = "Table";
pub const PDF_LIST_NUMBERING_ATTRIBUTE: &str = "ListNumbering";
pub const PDF_LIST_NUMBERING_NONE: &str = "None";
pub const PDF_LIST_NUMBERING_DISC: &str = "Disc";
pub const PDF_LIST_NUMBERING_CIRCLE: &str = "Circle";
pub const PDF_LIST_NUMBERING_SQUARE: &str = "Square";
pub const PDF_LIST_NUMBERING_DECIMAL: &str = "Decimal";
pub const PDF_LIST_NUMBERING_UPPER_ROMAN: &str = "UpperRoman";
pub const PDF_LIST_NUMBERING_LOWER_ROMAN: &str = "LowerRoman";
pub const PDF_LIST_NUMBERING_UPPER_ALPHA: &str = "UpperAlpha";
pub const PDF_LIST_NUMBERING_LOWER_ALPHA: &str = "LowerAlpha";
pub const PDF_TABLE_CELL_COL_SPAN_ATTRIBUTE: &str = "ColSpan";
pub const PDF_TABLE_CELL_HEADERS_ATTRIBUTE: &str = "Headers";
pub const PDF_TABLE_CELL_ROW_SPAN_ATTRIBUTE: &str = "RowSpan";
pub const PDF_TABLE_HEADER_SCOPE_ATTRIBUTE: &str = "Scope";
pub const PDF_TABLE_HEADER_SCOPE_COLUMN: &str = "Column";
pub const PDF_TABLE_HEADER_SCOPE_ROW: &str = "Row";
pub const PDF_PRINT_FIELD_ROLE_ATTRIBUTE: &str = "Role";
pub const PDF_PRINT_FIELD_CHECKED_ATTRIBUTE: &str = "checked";
pub const PDF_PRINT_FIELD_DESC_ATTRIBUTE: &str = "Desc";
pub const PDF_ROLE_RADIO_BUTTON_ATTRIBUTE: &str = "rb";
pub const PDF_ROLE_CHECK_BOX_ATTRIBUTE: &str = "cb";
pub const PDF_ROLE_PUSH_BUTTON_ATTRIBUTE: &str = "pb";
pub const PDF_ROLE_TEXT_VALUE_ATTRIBUTE: &str = "tv";
pub const PDF_CHECKED_ON_ATTRIBUTE: &str = "on";
pub const PDF_CHECKED_OFF_ATTRIBUTE: &str = "off";
pub const PDF_STRUCTURE_TYPE_ASIDE: &str = "Aside";
pub const PDF_STRUCTURE_TYPE_EMPHASIS: &str = "Em";
pub const PDF_STRUCTURE_TYPE_STRONG: &str = "Strong";

/// Tag types of a PDF structure element. `Unknown` is for an unrecognized tag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PdfTagType {
    /// Not present.
    #[default]
    None,
    Document,
    Part,
    Art,
    Sect,
    Div,
    BlockQuote,
    Caption,
    Toc,
    Toci,
    Index,
    NonStruct,
    P,
    H,
    H1,
    H2,
    H3,
    H4,
    H5,
    H6,
    L,
    Li,
    Lbl,
    LBody,
    Table,
    Tr,
    Th,
    Thead,
    Tbody,
    Tfoot,
    Td,
    Span,
    Link,
    Ruby,
    Rt,
    Figure,
    Formula,
    Form,
    /// Unrecognized.
    Unknown,
}
