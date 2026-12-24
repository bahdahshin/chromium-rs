// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of font_variant_ligatures_parser.h.
//!
//! Takes the `font-variant-ligatures` keywords one at a time. Each of the four
//! pairs (common, discretionary, historical, contextual) may be given once,
//! either with or without its `no-` prefix. The keywords are listed in the
//! order they were given.

use crate::token::{consume_ident, TokenStream, ValueId};
use crate::value::{finalize_keywords, FinalizedValue, ParseResult};

/// Parser state for `font-variant-ligatures`.
#[derive(Debug, Default)]
pub struct FontVariantLigaturesParser {
    saw_common_ligatures: bool,
    saw_discretionary_ligatures: bool,
    saw_historical_ligatures: bool,
    saw_contextual_ligatures: bool,
    result: Vec<ValueId>,
}

impl FontVariantLigaturesParser {
    /// Takes the next token if it is a ligature keyword.
    pub fn consume_ligature<S: TokenStream>(&mut self, stream: &mut S) -> ParseResult {
        let Some(value_id) = stream.peek().value_id() else {
            return ParseResult::UnknownValue;
        };
        let seen = match value_id {
            ValueId::NoCommonLigatures | ValueId::CommonLigatures => &mut self.saw_common_ligatures,
            ValueId::NoDiscretionaryLigatures | ValueId::DiscretionaryLigatures => {
                &mut self.saw_discretionary_ligatures
            }
            ValueId::NoHistoricalLigatures | ValueId::HistoricalLigatures => {
                &mut self.saw_historical_ligatures
            }
            ValueId::NoContextual | ValueId::Contextual => &mut self.saw_contextual_ligatures,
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
    /// call returns `normal`. The C++ code dereferences a null list in that
    /// case, so this port has no equivalent.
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
        let mut parser = FontVariantLigaturesParser::default();
        let mut results = Vec::new();
        while !stream.at_end() {
            let result = parser.consume_ligature(&mut stream);
            results.push(result);
            if result != ParseResult::ConsumedValue {
                break;
            }
        }
        (results, parser.finalize_value())
    }

    #[test]
    fn keywords_are_listed_in_given_order() {
        let (results, value) = parse_all("historical-ligatures common-ligatures");
        assert_eq!(
            results,
            vec![ParseResult::ConsumedValue, ParseResult::ConsumedValue]
        );
        assert_eq!(
            value,
            FinalizedValue::List(vec![
                ListItem::Keyword(ValueId::HistoricalLigatures),
                ListItem::Keyword(ValueId::CommonLigatures),
            ])
        );
    }

    #[test]
    fn no_prefix_shares_the_slot_of_its_pair() {
        let (results, value) = parse_all("common-ligatures no-common-ligatures");
        assert_eq!(
            results,
            vec![ParseResult::ConsumedValue, ParseResult::DisallowedValue]
        );
        assert_eq!(
            value,
            FinalizedValue::List(vec![ListItem::Keyword(ValueId::CommonLigatures)])
        );
    }

    #[test]
    fn each_pair_has_its_own_slot() {
        let (results, value) = parse_all(
            "no-discretionary-ligatures no-contextual common-ligatures historical-ligatures",
        );
        assert_eq!(
            results,
            vec![
                ParseResult::ConsumedValue,
                ParseResult::ConsumedValue,
                ParseResult::ConsumedValue,
                ParseResult::ConsumedValue,
            ]
        );
        match value {
            FinalizedValue::List(items) => assert_eq!(items.len(), 4),
            FinalizedValue::Normal => panic!("expected a list"),
        }
    }

    #[test]
    fn numeric_keyword_is_unknown_here() {
        let (results, value) = parse_all("lining-nums");
        assert_eq!(results, vec![ParseResult::UnknownValue]);
        assert_eq!(value, FinalizedValue::Normal);
    }

    #[test]
    fn nothing_parsed_gives_normal() {
        let mut parser = FontVariantLigaturesParser::default();
        assert_eq!(parser.finalize_value(), FinalizedValue::Normal);
    }
}
