// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of font_variant_numeric_parser.h.
//!
//! Takes the `font-variant-numeric` keywords one at a time. Each group may be
//! given once: figure style, spacing, fraction, ordinal and slashed zero. The
//! keywords are listed in the order they were given.

use crate::token::{consume_ident, TokenStream, ValueId};
use crate::value::{finalize_keywords, FinalizedValue, ParseResult};

/// Parser state for `font-variant-numeric`.
#[derive(Debug, Default)]
pub struct FontVariantNumericParser {
    saw_numeric_figure: bool,
    saw_numeric_spacing: bool,
    saw_numeric_fraction: bool,
    saw_ordinal: bool,
    saw_slashed_zero: bool,
    result: Vec<ValueId>,
}

impl FontVariantNumericParser {
    /// Takes the next token if it is a numeric keyword.
    pub fn consume_numeric<S: TokenStream>(&mut self, stream: &mut S) -> ParseResult {
        let Some(value_id) = stream.peek().value_id() else {
            return ParseResult::UnknownValue;
        };
        let seen = match value_id {
            ValueId::LiningNums | ValueId::OldstyleNums => &mut self.saw_numeric_figure,
            ValueId::ProportionalNums | ValueId::TabularNums => &mut self.saw_numeric_spacing,
            ValueId::DiagonalFractions | ValueId::StackedFractions => {
                &mut self.saw_numeric_fraction
            }
            ValueId::Ordinal => &mut self.saw_ordinal,
            ValueId::SlashedZero => &mut self.saw_slashed_zero,
            _ => return ParseResult::UnknownValue,
        };
        if *seen {
            return ParseResult::DisallowedValue;
        }
        *seen = true;
        if let Some(id) = consume_ident(stream) {
            self.result.push(id);
        }
        ParseResult::ConsumedValue
    }

    /// Returns the keywords in the order given, then clears them. A second
    /// call returns `normal`.
    pub fn finalize_value(&mut self) -> FinalizedValue {
        finalize_keywords(std::mem::take(&mut self.result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::test_stream::FakeStream;
    use crate::value::ListItem;

    fn parse_all(text: &str) -> (Vec<ParseResult>, FinalizedValue) {
        let mut stream = FakeStream::new(text);
        let mut parser = FontVariantNumericParser::default();
        let mut results = Vec::new();
        while !stream.at_end() {
            let result = parser.consume_numeric(&mut stream);
            results.push(result);
            if result != ParseResult::ConsumedValue {
                break;
            }
        }
        (results, parser.finalize_value())
    }

    #[test]
    fn keywords_are_listed_in_given_order() {
        let (results, value) = parse_all("slashed-zero ordinal tabular-nums");
        assert_eq!(
            results,
            vec![
                ParseResult::ConsumedValue,
                ParseResult::ConsumedValue,
                ParseResult::ConsumedValue
            ]
        );
        assert_eq!(
            value,
            FinalizedValue::List(vec![
                ListItem::Keyword(ValueId::SlashedZero),
                ListItem::Keyword(ValueId::Ordinal),
                ListItem::Keyword(ValueId::TabularNums),
            ])
        );
    }

    #[test]
    fn figure_style_is_given_once() {
        let (results, value) = parse_all("oldstyle-nums lining-nums");
        assert_eq!(
            results,
            vec![ParseResult::ConsumedValue, ParseResult::DisallowedValue]
        );
        assert_eq!(
            value,
            FinalizedValue::List(vec![ListItem::Keyword(ValueId::OldstyleNums)])
        );
    }

    #[test]
    fn fraction_and_spacing_are_separate_groups() {
        let (results, _) = parse_all("stacked-fractions diagonal-fractions");
        assert_eq!(
            results,
            vec![ParseResult::ConsumedValue, ParseResult::DisallowedValue]
        );
        let (results, _) = parse_all("proportional-nums tabular-nums");
        assert_eq!(
            results,
            vec![ParseResult::ConsumedValue, ParseResult::DisallowedValue]
        );
        let (results, _) = parse_all("proportional-nums stacked-fractions");
        assert_eq!(
            results,
            vec![ParseResult::ConsumedValue, ParseResult::ConsumedValue]
        );
    }

    #[test]
    fn unknown_keyword_is_reported() {
        let (results, value) = parse_all("common-ligatures");
        assert_eq!(results, vec![ParseResult::UnknownValue]);
        assert_eq!(value, FinalizedValue::Normal);
    }

    #[test]
    fn nothing_parsed_gives_normal() {
        let mut parser = FontVariantNumericParser::default();
        assert_eq!(parser.finalize_value(), FinalizedValue::Normal);
    }
}
