// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of font_variant_east_asian_parser.h.
//!
//! Takes the `font-variant-east-asian` keywords one at a time. Each of the
//! three groups (form, width, ruby) may be given once. `FinalizeValue` lists
//! the chosen keywords in the order form, width, ruby.

use crate::token::{consume_ident, TokenStream, ValueId};
use crate::value::{finalize_keywords, FinalizedValue, ParseResult};

/// Parser state for `font-variant-east-asian`.
#[derive(Debug, Default)]
pub struct FontVariantEastAsianParser {
    east_asian_form: Option<ValueId>,
    east_asian_width: Option<ValueId>,
    ruby: Option<ValueId>,
}

impl FontVariantEastAsianParser {
    /// Takes the next token if it is an east-asian keyword.
    pub fn consume_east_asian<S: TokenStream>(&mut self, stream: &mut S) -> ParseResult {
        let Some(value_id) = stream.peek().value_id() else {
            return ParseResult::UnknownValue;
        };
        match value_id {
            ValueId::Jis78
            | ValueId::Jis83
            | ValueId::Jis90
            | ValueId::Jis04
            | ValueId::Simplified
            | ValueId::Traditional => {
                if self.east_asian_form.is_some() {
                    return ParseResult::DisallowedValue;
                }
                self.east_asian_form = consume_ident(stream);
                ParseResult::ConsumedValue
            }
            ValueId::FullWidth | ValueId::ProportionalWidth => {
                if self.east_asian_width.is_some() {
                    return ParseResult::DisallowedValue;
                }
                self.east_asian_width = consume_ident(stream);
                ParseResult::ConsumedValue
            }
            ValueId::Ruby => {
                if self.ruby.is_some() {
                    return ParseResult::DisallowedValue;
                }
                self.ruby = consume_ident(stream);
                ParseResult::ConsumedValue
            }
            _ => ParseResult::UnknownValue,
        }
    }

    /// Returns the chosen keywords, and clears them. A second call returns
    /// `normal`, because nothing is left.
    pub fn finalize_value(&mut self) -> FinalizedValue {
        let items: Vec<ValueId> = [
            self.east_asian_form.take(),
            self.east_asian_width.take(),
            self.ruby.take(),
        ]
        .into_iter()
        .flatten()
        .collect();
        finalize_keywords(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::test_stream::FakeStream;
    use crate::value::ListItem;

    /// Parses every keyword in `text` and returns the results and the value.
    fn parse_all(text: &str) -> (Vec<ParseResult>, FinalizedValue) {
        let mut stream = FakeStream::new(text);
        let mut parser = FontVariantEastAsianParser::default();
        let mut results = Vec::new();
        while !stream.at_end() {
            let result = parser.consume_east_asian(&mut stream);
            results.push(result);
            if result != ParseResult::ConsumedValue {
                break;
            }
        }
        (results, parser.finalize_value())
    }

    #[test]
    fn single_form_keyword() {
        let (results, value) = parse_all("jis78");
        assert_eq!(results, vec![ParseResult::ConsumedValue]);
        assert_eq!(
            value,
            FinalizedValue::List(vec![ListItem::Keyword(ValueId::Jis78)])
        );
    }

    #[test]
    fn second_form_is_disallowed() {
        let (results, value) = parse_all("jis78 jis83");
        assert_eq!(
            results,
            vec![ParseResult::ConsumedValue, ParseResult::DisallowedValue]
        );
        assert_eq!(
            value,
            FinalizedValue::List(vec![ListItem::Keyword(ValueId::Jis78)])
        );
    }

    #[test]
    fn values_are_listed_in_form_width_ruby_order() {
        let (results, value) = parse_all("full-width ruby simplified");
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
                ListItem::Keyword(ValueId::Simplified),
                ListItem::Keyword(ValueId::FullWidth),
                ListItem::Keyword(ValueId::Ruby),
            ])
        );
    }

    #[test]
    fn proportional_width_shares_the_width_slot() {
        let (results, _) = parse_all("full-width proportional-width");
        assert_eq!(
            results,
            vec![ParseResult::ConsumedValue, ParseResult::DisallowedValue]
        );
    }

    #[test]
    fn unknown_keyword_is_reported() {
        let (results, value) = parse_all("bold");
        assert_eq!(results, vec![ParseResult::UnknownValue]);
        assert_eq!(value, FinalizedValue::Normal);
    }

    #[test]
    fn nothing_parsed_gives_normal() {
        let mut parser = FontVariantEastAsianParser::default();
        assert_eq!(parser.finalize_value(), FinalizedValue::Normal);
    }

    #[test]
    fn second_finalize_gives_normal() {
        let mut stream = FakeStream::new("ruby");
        let mut parser = FontVariantEastAsianParser::default();
        assert_eq!(
            parser.consume_east_asian(&mut stream),
            ParseResult::ConsumedValue
        );
        let _ = parser.finalize_value();
        assert_eq!(parser.finalize_value(), FinalizedValue::Normal);
    }
}
