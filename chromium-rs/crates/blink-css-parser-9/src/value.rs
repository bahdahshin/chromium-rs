// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Plain-data results of the font-variant parsers.
//!
//! The C++ parsers return `CSSValue` objects. These types keep the same
//! shape without the Blink object model: a space-separated list of keywords
//! and alternate-function values, or the `normal` keyword.

use crate::token::ValueId;

/// The result of a font-variant `Finalize` call.
#[derive(Clone, Debug, PartialEq)]
pub enum FinalizedValue {
    /// The `normal` keyword. Used when nothing was parsed.
    Normal,
    /// A space-separated list. Never empty.
    List(Vec<ListItem>),
}

/// One item of a space-separated value list.
#[derive(Clone, Debug, PartialEq)]
pub enum ListItem {
    /// A plain keyword.
    Keyword(ValueId),
    /// An alternate function, such as `stylistic(alt-one)`.
    Alternate(Alternate),
}

/// A `font-variant-alternates` function value: `function(alias, ...)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Alternate {
    /// The function name, one of the alternate-function keywords.
    pub function: ValueId,
    /// The custom identifiers inside the parentheses, in order.
    pub aliases: Vec<String>,
}

/// The result of one `Consume` call of a parser that takes keywords one by
/// one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseResult {
    /// The keyword was taken.
    ConsumedValue,
    /// The keyword is valid but was already given, or is not allowed here.
    DisallowedValue,
    /// The next token is not a keyword this parser handles.
    UnknownValue,
}

/// Builds a `FinalizedValue` from keyword items. Returns `normal` for an
/// empty list, as the C++ `FinalizeValue` methods do.
pub(crate) fn finalize_keywords(items: Vec<ValueId>) -> FinalizedValue {
    if items.is_empty() {
        FinalizedValue::Normal
    } else {
        FinalizedValue::List(items.into_iter().map(ListItem::Keyword).collect())
    }
}
