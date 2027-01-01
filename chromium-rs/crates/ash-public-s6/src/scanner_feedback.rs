// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/scanner/scanner_feedback.h` and `.cc`: turns a scanner action into the
//! dictionary that is sent with the feedback, and a value into text that a
//! user can read.

use std::collections::BTreeMap;

use chromium_base::value::{double_to_string, Dict, Value};

use crate::manta_scanner_proto::{
    CopyToClipboardAction, EmailAddress, NewContactAction, NewEventAction, NewGoogleDocAction,
    NewGoogleSheetAction, PhoneNumber, ScannerAction,
};

/// Adds `key` to `dict` when `value` is not empty, as the C++ code does.
fn set_if_not_empty(dict: &mut Dict, key: &str, value: String) {
    if !value.is_empty() {
        dict.insert(key.to_owned(), Value::String(value));
    }
}

/// Wraps `dict` as `{ key: dict }`, as `base::DictValue().Set(key, dict)` does.
fn wrap(key: &str, dict: Dict) -> Dict {
    BTreeMap::from([(key.to_owned(), Value::Dict(dict))])
}

/// `EmailAddressToDict`.
fn email_address_to_dict(email_address: EmailAddress) -> Dict {
    let mut dict = Dict::new();
    set_if_not_empty(&mut dict, "value", email_address.value);
    set_if_not_empty(&mut dict, "type", email_address.r#type);
    dict
}

/// `PhoneNumberToDict`.
fn phone_number_to_dict(phone_number: PhoneNumber) -> Dict {
    let mut dict = Dict::new();
    set_if_not_empty(&mut dict, "value", phone_number.value);
    set_if_not_empty(&mut dict, "type", phone_number.r#type);
    dict
}

/// `NewEventToDict`.
fn new_event_to_dict(new_event: NewEventAction) -> Dict {
    let mut dict = Dict::new();
    set_if_not_empty(&mut dict, "title", new_event.title);
    set_if_not_empty(&mut dict, "description", new_event.description);
    set_if_not_empty(&mut dict, "dates", new_event.dates);
    set_if_not_empty(&mut dict, "location", new_event.location);
    wrap("new_event", dict)
}

/// `NewContactToDict`.
fn new_contact_to_dict(new_contact: NewContactAction) -> Dict {
    let mut dict = Dict::new();
    set_if_not_empty(&mut dict, "given_name", new_contact.given_name);
    set_if_not_empty(&mut dict, "family_name", new_contact.family_name);
    set_if_not_empty(&mut dict, "email", new_contact.email);
    set_if_not_empty(&mut dict, "phone", new_contact.phone);
    if !new_contact.email_addresses.is_empty() {
        let list = new_contact
            .email_addresses
            .into_iter()
            .map(|email| Value::Dict(email_address_to_dict(email)))
            .collect();
        dict.insert("email_addresses".to_owned(), Value::List(list));
    }
    if !new_contact.phone_numbers.is_empty() {
        let list = new_contact
            .phone_numbers
            .into_iter()
            .map(|phone| Value::Dict(phone_number_to_dict(phone)))
            .collect();
        dict.insert("phone_numbers".to_owned(), Value::List(list));
    }
    wrap("new_contact", dict)
}

/// `NewGoogleDocToDict`.
fn new_google_doc_to_dict(new_google_doc: NewGoogleDocAction) -> Dict {
    let mut dict = Dict::new();
    set_if_not_empty(&mut dict, "title", new_google_doc.title);
    set_if_not_empty(&mut dict, "html_contents", new_google_doc.html_contents);
    wrap("new_google_doc", dict)
}

/// `NewGoogleSheetToDict`.
fn new_google_sheet_to_dict(new_google_sheet: NewGoogleSheetAction) -> Dict {
    let mut dict = Dict::new();
    set_if_not_empty(&mut dict, "title", new_google_sheet.title);
    set_if_not_empty(&mut dict, "csv_contents", new_google_sheet.csv_contents);
    wrap("new_google_sheet", dict)
}

/// `CopyToClipboardToDict`.
fn copy_to_clipboard_to_dict(copy_to_clipboard: CopyToClipboardAction) -> Dict {
    let mut dict = Dict::new();
    set_if_not_empty(&mut dict, "plain_text", copy_to_clipboard.plain_text);
    set_if_not_empty(&mut dict, "html_text", copy_to_clipboard.html_text);
    wrap("copy_to_clipboard", dict)
}

/// `ash::ScannerActionToDict`: the action as a dictionary with one key, the
/// action's name. An action that is not set gives an empty dictionary.
pub fn scanner_action_to_dict(action: ScannerAction) -> Dict {
    match action {
        ScannerAction::NewEvent(new_event) => new_event_to_dict(new_event),
        ScannerAction::NewContact(new_contact) => new_contact_to_dict(new_contact),
        ScannerAction::NewGoogleDoc(new_google_doc) => new_google_doc_to_dict(new_google_doc),
        ScannerAction::NewGoogleSheet(new_google_sheet) => {
            new_google_sheet_to_dict(new_google_sheet)
        }
        ScannerAction::CopyToClipboard(copy_to_clipboard) => {
            copy_to_clipboard_to_dict(copy_to_clipboard)
        }
        ScannerAction::NotSet => Dict::new(),
    }
}

/// A value that [`value_to_user_facing_string`] reads. It is `base::ValueView`:
/// a JSON-like value, or binary data, which has no user facing text. Binary data
/// can sit inside a list or a dictionary, which a [`Value`] cannot hold.
#[derive(Clone, Debug, PartialEq)]
pub enum ValueView<'a> {
    Null,
    Bool(bool),
    Int(i32),
    Double(f64),
    String(&'a str),
    /// `base::Value::BlobStorage`.
    Binary(&'a [u8]),
    List(Vec<ValueView<'a>>),
    /// Keys are in sorted order, as in `base::DictValue`.
    Dict(BTreeMap<&'a str, ValueView<'a>>),
}

impl<'a> From<&'a Value> for ValueView<'a> {
    fn from(value: &'a Value) -> Self {
        match value {
            Value::Null => ValueView::Null,
            Value::Bool(b) => ValueView::Bool(*b),
            Value::Int(i) => ValueView::Int(*i),
            Value::Double(d) => ValueView::Double(*d),
            Value::String(s) => ValueView::String(s),
            Value::List(list) => ValueView::List(list.iter().map(ValueView::from).collect()),
            Value::Dict(dict) => ValueView::Dict(
                dict.iter()
                    .map(|(key, value)| (key.as_str(), ValueView::from(value)))
                    .collect(),
            ),
        }
    }
}

/// `UserFacingValueWriter`. The output is `None` once the output grows past its
/// limit, or a value has no text, such as binary data or a dictionary or list
/// that is nested too deeply.
struct UserFacingValueWriter {
    /// `std::optional<std::string>`: `None` once the output is unusable.
    user_facing_string: Option<String>,
    path: Vec<String>,
    depth_limit: usize,
    output_limit: usize,
}

impl UserFacingValueWriter {
    fn new(depth_limit: usize, output_limit: usize) -> Self {
        Self {
            user_facing_string: Some(String::new()),
            path: Vec::new(),
            depth_limit,
            output_limit,
        }
    }

    fn build_string(&mut self, node: &ValueView<'_>) {
        match node {
            ValueView::Null => self.output_value("null"),
            ValueView::Bool(b) => self.output_value(if *b { "true" } else { "false" }),
            ValueView::Int(i) => self.output_value(&i.to_string()),
            ValueView::Double(d) => self.output_value(&double_to_string(*d)),
            ValueView::String(s) => self.output_value(s),
            ValueView::Binary(_) => self.user_facing_string = None,
            ValueView::Dict(dict) => {
                if self.path.len() >= self.depth_limit {
                    self.user_facing_string = None;
                    return;
                }
                for (key, value) in dict {
                    self.path.push((*key).to_owned());
                    self.build_string(value);
                    self.path.pop();
                }
            }
            ValueView::List(list) => {
                if self.path.len() >= self.depth_limit {
                    self.user_facing_string = None;
                    return;
                }
                for (index, value) in list.iter().enumerate() {
                    self.path.push(index.to_string());
                    self.build_string(value);
                    self.path.pop();
                }
            }
        }
    }

    fn output_value(&mut self, value: &str) {
        let Some(output) = self.user_facing_string.as_mut() else {
            return;
        };
        if let Some((first, rest)) = self.path.split_first() {
            output.push_str(first);
            for segment in rest {
                output.push('.');
                output.push_str(segment);
            }
            output.push_str(": ");
        }
        output.push_str(value);
        output.push('\n');
        if output.len() > self.output_limit {
            self.user_facing_string = None;
        }
    }
}

/// `ash::ValueToUserFacingString`: one `path: value` line per primitive value,
/// sorted by path. The output is `None` when it is longer than `output_limit`
/// bytes, when a dictionary or list is nested `depth_limit` levels deep, or when
/// the value holds binary data.
pub fn value_to_user_facing_string(
    value: &ValueView<'_>,
    depth_limit: usize,
    output_limit: usize,
) -> Option<String> {
    let mut writer = UserFacingValueWriter::new(depth_limit, output_limit);
    writer.build_string(value);
    writer.user_facing_string
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::JsonOptions;

    /// `base::test::ParseJson` with the default options of the C++ tests.
    fn parse_json(text: &str) -> Value {
        let options = JsonOptions {
            trailing_commas: true,
            ..JsonOptions::CHROMIUM_EXTENSIONS
        };
        match Value::from_json_with(text, options) {
            Some(value) => value,
            None => panic!("failed to parse {text:?}"),
        }
    }

    fn dict_of(text: &str) -> Dict {
        match parse_json(text) {
            Value::Dict(dict) => dict,
            other => panic!("not a dictionary: {other:?}"),
        }
    }

    #[test]
    fn unset_action_to_dict() {
        assert_eq!(scanner_action_to_dict(ScannerAction::NotSet), Dict::new());
    }

    #[test]
    fn new_event_action_to_dict() {
        let action = ScannerAction::NewEvent(NewEventAction {
            title: "\u{1F30F}".to_owned(),
            description: "formerly \"Geo Sync\"".to_owned(),
            dates: "20241014T160000/20241014T161500".to_owned(),
            location: "Wonderland".to_owned(),
        });
        assert_eq!(
            scanner_action_to_dict(action),
            dict_of(
                r#"{
                "new_event": {
                  "title": "🌏",
                  "description": "formerly \"Geo Sync\"",
                  "dates": "20241014T160000/20241014T161500",
                  "location": "Wonderland",
                }
              }"#
            )
        );
    }

    #[test]
    fn new_contact_action_to_dict() {
        let action = ScannerAction::NewContact(NewContactAction {
            given_name: "André".to_owned(),
            family_name: "François".to_owned(),
            email: "afrancois@example.com".to_owned(),
            phone: "+61400000000".to_owned(),
            email_addresses: vec![
                EmailAddress {
                    value: "afrancois@example.com".to_owned(),
                    r#type: "home".to_owned(),
                },
                EmailAddress {
                    value: "afrancois@work.example.com".to_owned(),
                    r#type: "work".to_owned(),
                },
            ],
            phone_numbers: vec![
                PhoneNumber {
                    value: "+61400000000".to_owned(),
                    r#type: "mobile".to_owned(),
                },
                PhoneNumber {
                    value: "+61390000000".to_owned(),
                    r#type: "home".to_owned(),
                },
            ],
        });
        assert_eq!(
            scanner_action_to_dict(action),
            dict_of(
                r#"{
                "new_contact": {
                  "given_name": "André",
                  "family_name": "François",
                  "email": "afrancois@example.com",
                  "phone": "+61400000000",
                  "email_addresses": [
                    { "value": "afrancois@example.com", "type": "home", },
                    { "value": "afrancois@work.example.com", "type": "work", },
                  ],
                  "phone_numbers": [
                    { "value": "+61400000000", "type": "mobile", },
                    { "value": "+61390000000", "type": "home", },
                  ],
                }
              }"#
            )
        );
    }

    #[test]
    fn new_google_doc_action_to_dict() {
        let action = ScannerAction::NewGoogleDoc(NewGoogleDocAction {
            title: "Doc Title".to_owned(),
            html_contents: "<span>Contents</span>".to_owned(),
        });
        assert_eq!(
            scanner_action_to_dict(action),
            dict_of(
                r#"{
                "new_google_doc": {
                  "title": "Doc Title",
                  "html_contents": "<span>Contents</span>",
                }
              }"#
            )
        );
    }

    #[test]
    fn new_google_sheet_action_to_dict() {
        let action = ScannerAction::NewGoogleSheet(NewGoogleSheetAction {
            title: "Sheet Title".to_owned(),
            csv_contents: "a,b\n1,2".to_owned(),
        });
        assert_eq!(
            scanner_action_to_dict(action),
            dict_of(
                r#"{
                "new_google_sheet": {
                  "title": "Sheet Title",
                  "csv_contents": "a,b\n1,2",
                }
              }"#
            )
        );
    }

    #[test]
    fn copy_to_clipboard_action_to_dict() {
        let action = ScannerAction::CopyToClipboard(CopyToClipboardAction {
            plain_text: "Hello".to_owned(),
            html_text: "<b>Hello</b>".to_owned(),
        });
        assert_eq!(
            scanner_action_to_dict(action),
            dict_of(
                r#"{
                "copy_to_clipboard": {
                  "plain_text": "Hello",
                  "html_text": "<b>Hello</b>",
                }
              }"#
            )
        );
    }

    struct Case {
        name: &'static str,
        json: &'static str,
        user_string: Option<&'static str>,
        depth_limit: usize,
        output_limit: usize,
    }

    const fn case(
        name: &'static str,
        json: &'static str,
        user_string: Option<&'static str>,
    ) -> Case {
        Case {
            name,
            json,
            user_string,
            depth_limit: 20,
            output_limit: 1000,
        }
    }

    #[test]
    fn value_to_user_facing_string_matches_expected() {
        let cases = [
            Case {
                name: "Basic",
                json: r#"{
                  "new_event": {
                    "title": "🌏",
                    "description": "formerly \"Geo Sync\"",
                    "dates": "20241014T160000/20241014T161500",
                    "location": "Wonderland",
                  }
                }"#,
                user_string: Some(
                    "new_event.dates: 20241014T160000/20241014T161500\n\
new_event.description: formerly \"Geo Sync\"\n\
new_event.location: Wonderland\n\
new_event.title: 🌏\n",
                ),
                depth_limit: 20,
                output_limit: 1000,
            },
            Case {
                name: "Complex",
                json: r#"{
                  "new_contact": {
                    "given_name": "André",
                    "family_name": "François",
                    "email": "afrancois@example.com",
                    "phone": "+61400000000",
                    "email_addresses": [
                      { "value": "afrancois@example.com", "type": "home", },
                      { "value": "afrancois@work.example.com", "type": "work", },
                    ],
                    "phone_numbers": [
                      { "value": "+61400000000", "type": "mobile", },
                      { "value": "+61390000000", "type": "home", },
                    ],
                  }
                }"#,
                user_string: Some(
                    "new_contact.email: afrancois@example.com\n\
new_contact.email_addresses.0.type: home\n\
new_contact.email_addresses.0.value: afrancois@example.com\n\
new_contact.email_addresses.1.type: work\n\
new_contact.email_addresses.1.value: afrancois@work.example.com\n\
new_contact.family_name: François\n\
new_contact.given_name: André\n\
new_contact.phone: +61400000000\n\
new_contact.phone_numbers.0.type: mobile\n\
new_contact.phone_numbers.0.value: +61400000000\n\
new_contact.phone_numbers.1.type: home\n\
new_contact.phone_numbers.1.value: +61390000000\n",
                ),
                depth_limit: 20,
                output_limit: 1000,
            },
            Case {
                name: "DoesNotHtmlEscapeStrings",
                json: r#"{
                  "copy_to_clipboard": {
                    "plain_text": "Hello",
                    "html_text": "\u003Cb>Hello\u003C/b>",
                  }
                }"#,
                user_string: Some(
                    "copy_to_clipboard.html_text: <b>Hello</b>\n\
copy_to_clipboard.plain_text: Hello\n",
                ),
                depth_limit: 20,
                output_limit: 1000,
            },
            case("PlainFalse", "false", Some("false\n")),
            case("PlainTrue", "true", Some("true\n")),
            case("PlainNull", "null", Some("null\n")),
            case("PlainNumber", "123", Some("123\n")),
            case("PlainString", "\"string\"", Some("string\n")),
            case(
                "NestedDict",
                r#"{ "a": { "b": { "c": 1, }, "d": 2, }, "e": 3, }"#,
                Some("a.b.c: 1\na.d: 2\ne: 3\n"),
            ),
            case(
                "NestedList",
                "[ [ [1], 2, ], 3, ]",
                Some("0.0.0: 1\n0.1: 2\n1: 3\n"),
            ),
            case(
                "DictInList",
                r#"[ { "a": 1, }, { "b": 2, }, ]"#,
                Some("0.a: 1\n1.b: 2\n"),
            ),
            case(
                "ListInDict",
                r#"{ "a": [1, 2], "b": [3, 4], }"#,
                Some("a.0: 1\na.1: 2\nb.0: 3\nb.1: 4\n"),
            ),
            Case {
                depth_limit: 3,
                ..case(
                    "HitsDepthLimitWithDictionary",
                    r#"{"a":{"b":{"c": 1}}}"#,
                    Some("a.b.c: 1\n"),
                )
            },
            Case {
                depth_limit: 2,
                ..case(
                    "ExceedsDepthLimitWithDictionary",
                    r#"{"a":{"b":{"c": 1}}}"#,
                    None,
                )
            },
            Case {
                depth_limit: 3,
                ..case("HitsDepthLimitWithList", "[[[1]]]", Some("0.0.0: 1\n"))
            },
            Case {
                depth_limit: 2,
                ..case("ExceedsDepthLimitWithList", "[[[1]]]", None)
            },
            Case {
                depth_limit: 3,
                ..case(
                    "HitsDepthLimitWithDictionaryAndList",
                    r#"[[{"a": 1}]]"#,
                    Some("0.0.a: 1\n"),
                )
            },
            Case {
                depth_limit: 2,
                ..case(
                    "ExceedsDepthLimitWithDictionaryAndList",
                    r#"[[{"a": 1}]]"#,
                    None,
                )
            },
            Case {
                output_limit: 10,
                ..case("HitsOutputLimit", "123456789", Some("123456789\n"))
            },
            Case {
                output_limit: 9,
                ..case("ExceedsOutputLimit", "123456789", None)
            },
        ];
        for case in cases {
            let value = parse_json(case.json);
            let user_string = value_to_user_facing_string(
                &ValueView::from(&value),
                case.depth_limit,
                case.output_limit,
            );
            assert_eq!(
                user_string.as_deref(),
                case.user_string,
                "case {}",
                case.name
            );
        }
    }

    #[test]
    fn value_to_user_facing_string_returns_none_with_binary() {
        let binary = [0x62u8, 0x69, 0x6e];
        assert_eq!(
            value_to_user_facing_string(&ValueView::Binary(&binary), 20, 1000),
            None
        );
    }

    #[test]
    fn value_to_user_facing_string_returns_none_with_nested_binary() {
        // The dictionary `{ "a": { "b": [binary] } }`.
        let binary = [0x62u8, 0x69, 0x6e];
        let nested = ValueView::Dict(BTreeMap::from([(
            "a",
            ValueView::Dict(BTreeMap::from([(
                "b",
                ValueView::List(vec![ValueView::Binary(&binary)]),
            )])),
        )]));
        assert_eq!(value_to_user_facing_string(&nested, 20, 1000), None);
    }
}
