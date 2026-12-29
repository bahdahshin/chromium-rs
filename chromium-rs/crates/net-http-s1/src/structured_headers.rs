// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/structured_headers.{h,cc}`: parsing and serializing
//! structured field values (RFC 9651).
//!
//! The C++ file wraps QUICHE and the Rust `sfv` crate. Neither is available to
//! this crate, so the types and the parser are in the `sfv` module, which is
//! written here after RFC 9651. The lenient and strict behaviour follows the
//! C++ tests, as the `sfv` module documents.
//!
//! The `sfv` functions in `structured_headers.cc` (`list_append_item()` and the
//! others) are the builder helpers of the `sfv` module. They are re-exported
//! in `crate::sfv`.
//!
//! The C++ functions `ParseParameterisedList` and `ParseListOfLists` are QUICHE
//! functions. Their behaviour is described on each function.

pub use crate::sfv::{
    BareItem, Dictionary, InnerList, ItemType, List, ListOfLists, ParameterisedIdentifier,
    ParameterisedList, ParameterizedItem, ParameterizedMember, Parameters,
};

use crate::sfv;

/// Parses an item, leniently. Same as `ParseItem()`.
pub fn parse_item(input: &[u8]) -> Option<ParameterizedItem> {
    sfv::decode_item(input, false)
}

/// Parses an item, strictly. Same as `ParseItemStrict()`.
pub fn parse_item_strict(input: &[u8]) -> Option<ParameterizedItem> {
    sfv::decode_item(input, true)
}

/// Parses a list, leniently. Same as `ParseList()`.
pub fn parse_list(input: &[u8]) -> Option<List> {
    sfv::decode_list(input, false)
}

/// Parses a list, strictly. Same as `ParseListStrict()`.
pub fn parse_list_strict(input: &[u8]) -> Option<List> {
    sfv::decode_list(input, true)
}

/// Parses a dictionary, leniently. Same as `ParseDictionary()`.
pub fn parse_dictionary(input: &[u8]) -> Option<Dictionary> {
    sfv::decode_dictionary(input, false)
}

/// Parses a dictionary, strictly. Same as `ParseDictionaryStrict()`.
pub fn parse_dictionary_strict(input: &[u8]) -> Option<Dictionary> {
    sfv::decode_dictionary(input, true)
}

/// Parses a list whose members are tokens with parameters, such as
/// `a;x=1, b`. Same as QUICHE's `ParseParameterisedList()`, which this port
/// implements from the same grammar: each member must be a token, and an inner
/// list is an error. The input is parsed strictly.
pub fn parse_parameterised_list(input: &[u8]) -> Option<ParameterisedList> {
    let list = sfv::decode_list(input, true)?;
    let mut out = Vec::with_capacity(list.len());
    for member in list {
        match member {
            ParameterizedMember::Item(ParameterizedItem {
                item: BareItem::Token(identifier),
                params,
            }) => out.push(ParameterisedIdentifier { identifier, params }),
            _ => return None,
        }
    }
    Some(out)
}

/// Parses a list whose members are inner lists of items, such as
/// `(a b) (c)`. Same as QUICHE's `ParseListOfLists()`. The input is parsed
/// strictly. Each member must be an inner list, and an inner list may not have
/// parameters, because `ListOfLists` has no place for them.
pub fn parse_list_of_lists(input: &[u8]) -> Option<ListOfLists> {
    let list = sfv::decode_list(input, true)?;
    let mut out = Vec::with_capacity(list.len());
    for member in list {
        match member {
            ParameterizedMember::InnerList(InnerList { items, params }) if params.is_empty() => {
                out.push(items)
            }
            _ => return None,
        }
    }
    Some(out)
}

/// Serializes an item with its parameters. Same as `SerializeItem()`.
pub fn serialize_item(item: &ParameterizedItem) -> Option<String> {
    sfv::serialize_item(item)
}

/// Serializes a bare item. Same as `SerializeItem(ItemView)`, which is the
/// overload that takes a bare item.
pub fn serialize_bare_item(item: &BareItem) -> Option<String> {
    sfv::serialize_bare_item(item)
}

/// Serializes a list. Same as `SerializeList()`.
pub fn serialize_list(list: &List) -> Option<String> {
    sfv::serialize_list(list)
}

/// Serializes a dictionary. Same as `SerializeDictionary()`.
pub fn serialize_dictionary(dictionary: &Dictionary) -> Option<String> {
    sfv::serialize_dictionary(dictionary)
}

/// Returns the name of an item type. Same as `ItemTypeToString()`.
pub fn item_type_to_string(item_type: ItemType) -> &'static str {
    sfv::item_type_to_string(item_type)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(value: i64) -> BareItem {
        BareItem::Integer(value)
    }

    fn item(value: BareItem) -> ParameterizedMember {
        ParameterizedMember::Item(ParameterizedItem {
            item: value,
            params: Vec::new(),
        })
    }

    fn param(key: &str, value: BareItem) -> (String, BareItem) {
        (key.to_string(), value)
    }

    // TEST(StructuredHeadersLenientTest, TrailingDecimal)
    #[test]
    fn lenient_trailing_decimal() {
        // RFC 9651 requires a digit after the decimal point. Lenient mode
        // accepts a trailing dot at the end of the input.
        let input = b"1.";
        assert_eq!(parse_item_strict(input), None);
        let result = parse_item(input).expect("lenient parse of \"1.\"");
        assert!(result.item.is_decimal());
        assert_eq!(result.item.get_decimal(), Some(1.0));
    }

    // TEST(StructuredHeadersLenientTest, ByteSequenceWhitespace)
    #[test]
    fn lenient_byte_sequence_whitespace() {
        let input1 = b": Zm9v   :";
        assert_eq!(parse_item_strict(input1), None);
        let result = parse_item(input1).expect("lenient parse with spaces");
        assert_eq!(result.item.get_if_byte_sequence(), Some(&b"foo"[..]));

        // Vertical tab (0x0b) counts as whitespace, as in Abseil's ascii_isspace.
        let input2 = b":mmmM\ncm\x0b:";
        assert_eq!(parse_item_strict(input2), None);
        let result2 = parse_item(input2).expect("lenient parse with newline and VT");
        assert!(result2.item.get_if_byte_sequence().is_some());
    }

    // TEST(StructuredHeadersLenientTest, ByteSequenceDotAsPadding)
    #[test]
    fn lenient_byte_sequence_dot_as_padding() {
        // `.` stands for `=`. ":Zm9.:" is "Zm9=", which is "fo".
        let input = b":Zm9.:";
        assert_eq!(parse_item_strict(input), None);
        let result = parse_item(input).expect("lenient parse with dot padding");
        assert_eq!(result.item.get_if_byte_sequence(), Some(&b"fo"[..]));
    }

    // TEST(StructuredHeadersLenientTest, ByteSequencePartialPadding)
    #[test]
    fn lenient_byte_sequence_partial_padding() {
        // One `=` where two are expected is rejected in strict mode, and
        // accepted in lenient mode.
        let input = b":Zg=:";
        assert_eq!(parse_item_strict(input), None);
        let result = parse_item(input).expect("lenient parse with partial padding");
        assert_eq!(result.item.get_if_byte_sequence(), Some(&b"f"[..]));
    }

    // TEST(StructuredHeadersLenientTest, DuplicateParameterKeysPreserveOrder)
    #[test]
    fn duplicate_parameter_keys_preserve_order() {
        let item = parse_item_strict(b"token;a=1;b=2;a=3;c=4;b=5").expect("strict parse");
        assert_eq!(
            item.params,
            vec![param("a", int(3)), param("b", int(5)), param("c", int(4)),]
        );

        // More than 16 distinct keys, with overwrites before and after the
        // limit. The order must not change.
        let large = parse_item_strict(
            b"token;k0=0;k1=1;k2=2;k3=3;k4=4;k5=5;k6=6;k7=7;k8=8;k9=9;\
              k10=10;k11=11;k12=12;k13=13;k14=14;k15=15;k16=16;k17=17;\
              k0=100;k17=117",
        )
        .expect("strict parse of large parameter list");
        assert_eq!(large.params.len(), 18);
        assert_eq!(large.params[0], param("k0", int(100)));
        assert_eq!(large.params[17], param("k17", int(117)));

        let list = parse_list_strict(b"(1 2);x=1;y=2;x=3").expect("strict list parse");
        assert_eq!(list.len(), 1);
        let inner = list[0].get_if_inner_list().expect("inner list");
        assert_eq!(inner.params, vec![param("x", int(3)), param("y", int(2))]);
    }

    // TEST(StructuredHeadersLenientTest, DuplicateDictionaryKeysPreserveOrder)
    #[test]
    fn duplicate_dictionary_keys_preserve_order() {
        let dict = parse_dictionary_strict(b"a=(1 2);p=1, b=2;q=3, a=3, b=(4)")
            .expect("strict dictionary parse");
        assert_eq!(
            dict.members,
            vec![
                ("a".to_string(), item(int(3))),
                (
                    "b".to_string(),
                    ParameterizedMember::InnerList(InnerList {
                        items: vec![ParameterizedItem {
                            item: int(4),
                            params: Vec::new(),
                        }],
                        params: Vec::new(),
                    }),
                ),
            ]
        );
    }

    #[test]
    fn strict_rejects_what_lenient_accepts_in_items() {
        assert_eq!(parse_item_strict(b"1."), None);
        assert_eq!(parse_item_strict(b":Zg=:"), None);
        assert_eq!(parse_item_strict(b": Zm9v:"), None);
        assert!(parse_item_strict(b":Zm9v:").is_some());
    }

    #[test]
    fn bare_item_types() {
        let result = parse_item_strict(b"-12.5").expect("decimal");
        assert_eq!(result.item, BareItem::Decimal(-12_500));
        assert_eq!(result.item.get_decimal(), Some(-12.5));
        assert_eq!(parse_item_strict(b"42").map(|i| i.item), Some(int(42)));
        assert_eq!(
            parse_item_strict(b"?1").map(|i| i.item),
            Some(BareItem::Boolean(true))
        );
        assert_eq!(
            parse_item_strict(b"?0").map(|i| i.item),
            Some(BareItem::Boolean(false))
        );
        assert_eq!(
            parse_item_strict(br#""a\"b\\c""#).map(|i| i.item),
            Some(BareItem::String("a\"b\\c".to_string()))
        );
        assert_eq!(
            parse_item_strict(b"*abc/def").map(|i| i.item),
            Some(BareItem::Token("*abc/def".to_string()))
        );
        assert_eq!(parse_item_strict(b"1234567890123456"), None);
        assert_eq!(parse_item_strict(b"1234567890123.0"), None);
        assert_eq!(parse_item_strict(b"1.2345"), None);
        assert_eq!(parse_item_strict(b""), None);
        assert_eq!(parse_item_strict(b"x y"), None);
    }

    #[test]
    fn serialization_round_trips() {
        let list = parse_list_strict(b"a, (b c);p=?0, 1.50;k").expect("list");
        assert_eq!(
            serialize_list(&list).as_deref(),
            Some("a, (b c);p=?0, 1.5;k")
        );
        let dict = parse_dictionary_strict(b"a=1, b, c=(x);z").expect("dictionary");
        assert_eq!(
            serialize_dictionary(&dict).as_deref(),
            Some("a=1, b, c=(x);z")
        );
        let item = parse_item_strict(b":Zm9v:").expect("byte sequence");
        assert_eq!(serialize_item(&item).as_deref(), Some(":Zm9v:"));
        assert_eq!(
            serialize_bare_item(&BareItem::ByteSequence(b"f".to_vec())).as_deref(),
            Some(":Zg==:")
        );
        assert_eq!(
            serialize_bare_item(&BareItem::Decimal(-500)).as_deref(),
            Some("-0.5")
        );
        assert_eq!(
            serialize_bare_item(&BareItem::Decimal(3000)).as_deref(),
            Some("3.0")
        );
        assert_eq!(
            serialize_bare_item(&BareItem::Integer(INTEGER_MAX_FOR_TEST + 1)),
            None
        );
    }

    const INTEGER_MAX_FOR_TEST: i64 = sfv::INTEGER_MAX;

    #[test]
    fn parameterised_list_and_list_of_lists() {
        let identifiers = parse_parameterised_list(b"a;x=1, b").expect("identifiers");
        assert_eq!(identifiers.len(), 2);
        assert_eq!(identifiers[0].identifier, "a");
        assert_eq!(identifiers[0].params, vec![param("x", int(1))]);
        assert_eq!(parse_parameterised_list(b"1"), None);
        let lists = parse_list_of_lists(b"(a b), (c)").expect("lists of lists");
        assert_eq!(lists.len(), 2);
        assert_eq!(lists[0].len(), 2);
        assert_eq!(parse_list_of_lists(b"(a);p=1"), None);
        assert_eq!(item_type_to_string(ItemType::ByteSequence), "Byte Sequence");
    }
}
