// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of font_variant_alternates_parser.{h,cc}.
//!
//! Takes the `font-variant-alternates` values one at a time. A value is either
//! `historical-forms`, or an alternate function: `stylistic()`, `styleset()`,
//! `character-variant()`, `swash()`, `ornaments()` or `annotation()`. Each
//! function may appear once. `styleset()` and `character-variant()` take one
//! or more names. The others take exactly one name.

use crate::token::{consume_custom_ident_list, consume_ident, TokenStream, ValueId};
use crate::value::{Alternate, FinalizedValue, ListItem, ParseResult};

/// Parser state for `font-variant-alternates`.
#[derive(Clone, Debug, Default)]
pub struct FontVariantAlternatesParser {
    stylistic: Option<Alternate>,
    historical_forms: Option<ValueId>,
    styleset: Option<Alternate>,
    character_variant: Option<Alternate>,
    swash: Option<Alternate>,
    ornaments: Option<Alternate>,
    annotation: Option<Alternate>,
}

impl FontVariantAlternatesParser {
    /// Takes the next `font-variant-alternates` value.
    ///
    /// `revert_rule_enabled` tells whether `revert-rule` is a CSS-wide keyword
    /// for this context. It decides which alias names are valid.
    pub fn consume_alternates<S: TokenStream>(
        &mut self,
        stream: &mut S,
        revert_rule_enabled: bool,
    ) -> ParseResult {
        if !self.consume_historical_forms(stream)
            && !self.consume_alternate(stream, revert_rule_enabled)
        {
            return ParseResult::UnknownValue;
        }
        ParseResult::ConsumedValue
    }

    /// Takes `historical-forms`. The C++ code does not check for a second
    /// occurrence, so a second one replaces the first. The port keeps that.
    fn consume_historical_forms<S: TokenStream>(&mut self, stream: &mut S) -> bool {
        if stream.peek().value_id() != Some(ValueId::HistoricalForms) {
            return false;
        }
        self.historical_forms = consume_ident(stream);
        true
    }

    fn consume_alternate<S: TokenStream>(
        &mut self,
        stream: &mut S,
        revert_rule_enabled: bool,
    ) -> bool {
        let peek = stream.peek();
        let Some(function) = peek.function_id() else {
            return false;
        };
        let slot_is_free = match function {
            ValueId::Stylistic => self.stylistic.is_none(),
            ValueId::Styleset => self.styleset.is_none(),
            ValueId::CharacterVariant => self.character_variant.is_none(),
            ValueId::Swash => self.swash.is_none(),
            ValueId::Ornaments => self.ornaments.is_none(),
            ValueId::Annotation => self.annotation.is_none(),
            _ => false,
        };
        if !slot_is_free {
            return false;
        }
        let multiple_idents_allowed =
            matches!(function, ValueId::Styleset | ValueId::CharacterVariant);

        // The RestoringBlockGuard in the C++ code. On failure the stream goes
        // back to before the function token. On success the closing token is
        // consumed.
        let saved = stream.save();
        stream.enter_block();
        stream.consume_whitespace();
        let aliases = consume_custom_ident_list(stream, revert_rule_enabled);
        let valid = match &aliases {
            Some(list) => stream.at_end() && (list.len() <= 1 || multiple_idents_allowed),
            None => false,
        };
        let Some(aliases) = aliases.filter(|_| valid) else {
            stream.restore(saved);
            return false;
        };
        stream.exit_block();
        stream.consume_whitespace();

        let alternate = Alternate { function, aliases };
        match function {
            ValueId::Stylistic => self.stylistic = Some(alternate),
            ValueId::Styleset => self.styleset = Some(alternate),
            ValueId::CharacterVariant => self.character_variant = Some(alternate),
            ValueId::Swash => self.swash = Some(alternate),
            ValueId::Ornaments => self.ornaments = Some(alternate),
            ValueId::Annotation => self.annotation = Some(alternate),
            _ => return false,
        }
        true
    }

    /// Builds the value. The order is stylistic, historical-forms, styleset,
    /// character-variant, swash, ornaments, annotation. Unlike the other
    /// parsers, this does not clear the state, so it can be called again.
    pub fn finalize_value(&self) -> FinalizedValue {
        let mut items = Vec::new();
        if let Some(alternate) = &self.stylistic {
            items.push(ListItem::Alternate(alternate.clone()));
        }
        if let Some(id) = self.historical_forms {
            items.push(ListItem::Keyword(id));
        }
        for alternate in [
            &self.styleset,
            &self.character_variant,
            &self.swash,
            &self.ornaments,
            &self.annotation,
        ]
        .into_iter()
        .flatten()
        {
            items.push(ListItem::Alternate(alternate.clone()));
        }
        if items.is_empty() {
            FinalizedValue::Normal
        } else {
            FinalizedValue::List(items)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::test_stream::FakeStream;

    fn parse_one(text: &str) -> (ParseResult, usize, FontVariantAlternatesParser) {
        let mut stream = FakeStream::new(text);
        let mut parser = FontVariantAlternatesParser::default();
        let result = parser.consume_alternates(&mut stream, false);
        let position = stream.save();
        (result, position, parser)
    }

    fn alternate(function: ValueId, aliases: &[&str]) -> ListItem {
        ListItem::Alternate(Alternate {
            function,
            aliases: aliases.iter().map(|s| s.to_string()).collect(),
        })
    }

    #[test]
    fn historical_forms_is_a_keyword() {
        let (result, _, parser) = parse_one("historical-forms");
        assert_eq!(result, ParseResult::ConsumedValue);
        assert_eq!(
            parser.finalize_value(),
            FinalizedValue::List(vec![ListItem::Keyword(ValueId::HistoricalForms)])
        );
    }

    #[test]
    fn one_name_is_accepted_for_stylistic() {
        let (result, _, parser) = parse_one("stylistic(alt-one)");
        assert_eq!(result, ParseResult::ConsumedValue);
        assert_eq!(
            parser.finalize_value(),
            FinalizedValue::List(vec![alternate(ValueId::Stylistic, &["alt-one"])])
        );
    }

    #[test]
    fn stylistic_rejects_two_names() {
        let (result, position, parser) = parse_one("stylistic(a, b)");
        assert_eq!(result, ParseResult::UnknownValue);
        assert_eq!(position, 0, "the stream must go back to the start");
        assert_eq!(parser.finalize_value(), FinalizedValue::Normal);
    }

    #[test]
    fn styleset_accepts_several_names() {
        let (result, _, parser) = parse_one("styleset(a, b, c)");
        assert_eq!(result, ParseResult::ConsumedValue);
        assert_eq!(
            parser.finalize_value(),
            FinalizedValue::List(vec![alternate(ValueId::Styleset, &["a", "b", "c"])])
        );
    }

    #[test]
    fn character_variant_accepts_several_names() {
        // The names are comma-separated, so "x y" alone would be invalid.
        let (result, _, _) = parse_one("character-variant(x, y)");
        assert_eq!(result, ParseResult::ConsumedValue);
    }

    #[test]
    fn empty_function_is_unknown() {
        let (result, _, parser) = parse_one("swash()");
        assert_eq!(result, ParseResult::UnknownValue);
        assert_eq!(parser.finalize_value(), FinalizedValue::Normal);
    }

    #[test]
    fn css_wide_keyword_is_not_a_name() {
        let (result, _, _) = parse_one("ornaments(inherit)");
        assert_eq!(result, ParseResult::UnknownValue);
        let (result, _, _) = parse_one("ornaments(default)");
        assert_eq!(result, ParseResult::UnknownValue);
    }

    #[test]
    fn revert_rule_is_a_name_only_when_disabled() {
        let mut stream = FakeStream::new("ornaments(revert-rule)");
        let mut parser = FontVariantAlternatesParser::default();
        assert_eq!(
            parser.consume_alternates(&mut stream, true),
            ParseResult::UnknownValue
        );
        let mut stream = FakeStream::new("ornaments(revert-rule)");
        let mut parser = FontVariantAlternatesParser::default();
        assert_eq!(
            parser.consume_alternates(&mut stream, false),
            ParseResult::ConsumedValue
        );
    }

    #[test]
    fn second_use_of_a_function_is_unknown() {
        let mut stream = FakeStream::new("swash(a) swash(b)");
        let mut parser = FontVariantAlternatesParser::default();
        assert_eq!(
            parser.consume_alternates(&mut stream, false),
            ParseResult::ConsumedValue
        );
        assert_eq!(
            parser.consume_alternates(&mut stream, false),
            ParseResult::UnknownValue
        );
    }

    #[test]
    fn unknown_function_is_unknown() {
        let (result, _, _) = parse_one("rotate(a)");
        assert_eq!(result, ParseResult::UnknownValue);
    }

    #[test]
    fn list_order_is_fixed_not_parse_order() {
        let mut stream = FakeStream::new("annotation(n) historical-forms stylistic(s)");
        let mut parser = FontVariantAlternatesParser::default();
        for _ in 0..3 {
            stream.consume_whitespace();
            assert_eq!(
                parser.consume_alternates(&mut stream, false),
                ParseResult::ConsumedValue
            );
        }
        assert_eq!(
            parser.finalize_value(),
            FinalizedValue::List(vec![
                alternate(ValueId::Stylistic, &["s"]),
                ListItem::Keyword(ValueId::HistoricalForms),
                alternate(ValueId::Annotation, &["n"]),
            ])
        );
    }

    #[test]
    fn historical_forms_twice_keeps_the_last_one_as_in_cpp() {
        let mut stream = FakeStream::new("historical-forms historical-forms");
        let mut parser = FontVariantAlternatesParser::default();
        assert_eq!(
            parser.consume_alternates(&mut stream, false),
            ParseResult::ConsumedValue
        );
        assert_eq!(
            parser.consume_alternates(&mut stream, false),
            ParseResult::ConsumedValue
        );
        assert_eq!(
            parser.finalize_value(),
            FinalizedValue::List(vec![ListItem::Keyword(ValueId::HistoricalForms)])
        );
    }

    #[test]
    fn trailing_tokens_fail_the_function() {
        let (result, position, _) = parse_one("stylistic(a b");
        assert_eq!(result, ParseResult::UnknownValue);
        assert_eq!(position, 0);
    }
}
