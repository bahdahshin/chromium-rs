// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/legal_message_line_unittest.cc`.
//!
//! ICU is not in any crate, so the tests use [`TestFormatter`], which
//! implements the part of the ICU MessageFormat syntax that these cases use:
//! doubled apostrophes, quoted literals that start with "'{" or "'}", and the
//! numbered arguments "{0}" to "{6}". The expected values are the ones of the
//! C++ tests.

use chromium_base::value::{Dict, JsonOptions, List, Value};

use super::*;

/// A stand-in for ICU's MessageFormat, see the module documentation.
struct TestFormatter;

impl MessageFormat for TestFormatter {
    fn format_with_numbered_args(&self, pattern: &str, args: &[&str]) -> String {
        let chars: Vec<char> = pattern.chars().collect();
        let mut out = String::new();
        let mut in_quote = false;
        let mut i = 0;
        while let Some(&c) = chars.get(i) {
            if in_quote {
                if c == '\'' {
                    if chars.get(i + 1) == Some(&'\'') {
                        out.push('\'');
                        i += 2;
                    } else {
                        in_quote = false;
                        i += 1;
                    }
                } else {
                    out.push(c);
                    i += 1;
                }
                continue;
            }
            match c {
                '\'' => {
                    if chars.get(i + 1) == Some(&'\'') {
                        out.push('\'');
                        i += 2;
                    } else if matches!(chars.get(i + 1), Some(&'{') | Some(&'}')) {
                        in_quote = true;
                        i += 1;
                    } else {
                        out.push('\'');
                        i += 1;
                    }
                }
                '{' => {
                    let digit = chars.get(i + 1).and_then(|d| d.to_digit(10));
                    let close = chars.get(i + 2);
                    match (digit, close) {
                        (Some(d), Some(&'}')) => match args.get(d as usize) {
                            Some(arg) => out.push_str(arg),
                            None => return String::new(),
                        },
                        _ => return String::new(),
                    }
                    i += 3;
                }
                // An unmatched '}' is an error.
                '}' => return String::new(),
                _ => {
                    out.push(c);
                    i += 1;
                }
            }
        }
        out
    }
}

/// `TestLegalMessageLine(text, links)`: a line with the given text and links.
fn test_line(text: &str, links: Vec<Link>) -> LegalMessageLine {
    LegalMessageLine {
        text: text.to_owned(),
        links,
    }
}

/// `operator<<` of the C++ test, for the assertion messages.
fn describe(lines: &LegalMessageLines) -> String {
    let mut out = String::from("[");
    for line in lines {
        out.push_str(&format!("{{text: '{}', links: [", line.text()));
        for link in line.links() {
            out.push_str(&format!(
                "{{range: ({}, {}), url: '{}'}}",
                link.range.start(),
                link.range.end(),
                link.url
            ));
        }
        out.push_str("]}");
    }
    out.push(']');
    out
}

/// A test case: the JSON of a legal message, the expected lines, and whether
/// the apostrophes are escaped.
struct TestCase {
    message_json: &'static str,
    expected_lines: LegalMessageLines,
    escape_apostrophes: bool,
}

fn test_cases() -> Vec<TestCase> {
    vec![
        TestCase {
            message_json: "{  \"line\" : [ {     \"template\": \"This is the entire message.\"  } ]}",
            expected_lines: vec![test_line("This is the entire message.", vec![])],
            escape_apostrophes: false,
        },
        TestCase {
            message_json: "{  \"line\" : [ {     \"template\": \"Panda {0}.\",     \"template_parameter\": [ {        \"display_text\": \"bears are fuzzy\",        \"url\": \"http://www.example.com\"     } ]  } ]}",
            expected_lines: vec![test_line(
                "Panda bears are fuzzy.",
                vec![Link::new(6, 21, "http://www.example.com")],
            )],
            escape_apostrophes: false,
        },
        // Legal message is invalid, so lines should be empty.
        TestCase {
            message_json: "{  \"line\" : [ {     \"template\": \"Panda {0}.\",     \"template_parameter\": [ {        \"display_text\": \"bear\"     } ]  } ]}",
            expected_lines: vec![],
            escape_apostrophes: false,
        },
        // Legal message is invalid, so lines should be empty.
        TestCase {
            message_json: "{  \"line\" : [ {    \"template\": \"Panda {0}.\",    \"template_parameter\": [ {      \"url\": \"http://www.example.com\"     } ]  } ]}",
            expected_lines: vec![],
            escape_apostrophes: false,
        },
        TestCase {
            message_json: "{  \"line\" : [ {    \"template\": \"Panda '{'{0}'}' '{1}' don't $1.\",    \"template_parameter\": [ {      \"display_text\": \"bears\",      \"url\": \"http://www.example.com\"     } ]  } ]}",
            expected_lines: vec![test_line(
                "Panda {bears} {1} don't $1.",
                vec![Link::new(7, 12, "http://www.example.com")],
            )],
            escape_apostrophes: false,
        },
        // Consecutive dollar signs do not expand correctly.
        TestCase {
            message_json: "{  \"line\" : [ {     \"template\": \"$$\"  } ]}",
            expected_lines: vec![test_line("$$$", vec![])],
            escape_apostrophes: false,
        },
        // "${" does not expand correctly.
        TestCase {
            message_json: "{  \"line\" : [ {    \"template\": \"${0}\",    \"template_parameter\": [ {      \"display_text\": \"bears\",      \"url\": \"http://www.example.com\"    } ]  } ]}",
            expected_lines: vec![],
            escape_apostrophes: false,
        },
        TestCase {
            message_json: "{  \"line\" : [ {    \"template\": \"Panda {0} like {2} eat {1}.\",    \"template_parameter\": [ {      \"display_text\": \"bears\",      \"url\": \"http://www.example.com/0\"    }, {      \"display_text\": \"bamboo\",      \"url\": \"http://www.example.com/1\"    }, {      \"display_text\": \"to\",      \"url\": \"http://www.example.com/2\"    } ]  } ]}",
            expected_lines: vec![test_line(
                "Panda bears like to eat bamboo.",
                vec![
                    Link::new(6, 11, "http://www.example.com/0"),
                    Link::new(24, 30, "http://www.example.com/1"),
                    Link::new(17, 19, "http://www.example.com/2"),
                ],
            )],
            escape_apostrophes: false,
        },
        TestCase {
            message_json: "{  \"line\" : [ {    \"template\": \"Panda {0}\",    \"template_parameter\": [ {      \"display_text\": \"bears\",      \"url\": \"http://www.example.com/line_0_param_0\"    } ]  }, {    \"template\": \"like {1} eat {0}.\",    \"template_parameter\": [ {      \"display_text\": \"bamboo\",      \"url\": \"http://www.example.com/line_1_param_0\"    }, {      \"display_text\": \"to\",      \"url\": \"http://www.example.com/line_1_param_1\"    } ]  }, {    \"template\": \"The {0}.\",    \"template_parameter\": [ {      \"display_text\": \"end\",      \"url\": \"http://www.example.com/line_2_param_0\"    } ]  } ]}",
            expected_lines: vec![
                test_line(
                    "Panda bears",
                    vec![Link::new(6, 11, "http://www.example.com/line_0_param_0")],
                ),
                test_line(
                    "like to eat bamboo.",
                    vec![
                        Link::new(12, 18, "http://www.example.com/line_1_param_0"),
                        Link::new(5, 7, "http://www.example.com/line_1_param_1"),
                    ],
                ),
                test_line(
                    "The end.",
                    vec![Link::new(4, 7, "http://www.example.com/line_2_param_0")],
                ),
            ],
            escape_apostrophes: false,
        },
        TestCase {
            // The "\n" of the C++ source is a newline inside the JSON string.
            message_json: "{  \"line\" : [ {    \"template\": \"Panda {0}\nlike {2} eat {1}.\nThe {3}.\",    \"template_parameter\": [ {      \"display_text\": \"bears\",      \"url\": \"http://www.example.com/0\"    }, {      \"display_text\": \"bamboo\",      \"url\": \"http://www.example.com/1\"    }, {      \"display_text\": \"to\",      \"url\": \"http://www.example.com/2\"    }, {      \"display_text\": \"end\",      \"url\": \"http://www.example.com/3\"    } ]  } ]}",
            expected_lines: vec![test_line(
                "Panda bears\nlike to eat bamboo.\nThe end.",
                vec![
                    Link::new(6, 11, "http://www.example.com/0"),
                    Link::new(24, 30, "http://www.example.com/1"),
                    Link::new(17, 19, "http://www.example.com/2"),
                    Link::new(36, 39, "http://www.example.com/3"),
                ],
            )],
            escape_apostrophes: false,
        },
        TestCase {
            message_json: "{  \"line\" : [ {    \"template\": \"a{0} b{1} c{2} d{3} e{4} f{5} g{6}\",    \"template_parameter\": [ {      \"display_text\": \"A\",      \"url\": \"http://www.example.com/0\"    }, {      \"display_text\": \"B\",      \"url\": \"http://www.example.com/1\"    }, {      \"display_text\": \"C\",      \"url\": \"http://www.example.com/2\"    }, {      \"display_text\": \"D\",      \"url\": \"http://www.example.com/3\"    }, {      \"display_text\": \"E\",      \"url\": \"http://www.example.com/4\"    }, {      \"display_text\": \"F\",      \"url\": \"http://www.example.com/5\"    }, {      \"display_text\": \"G\",      \"url\": \"http://www.example.com/6\"    } ]  } ]}",
            expected_lines: vec![test_line(
                "aA bB cC dD eE fF gG",
                vec![
                    Link::new(1, 2, "http://www.example.com/0"),
                    Link::new(4, 5, "http://www.example.com/1"),
                    Link::new(7, 8, "http://www.example.com/2"),
                    Link::new(10, 11, "http://www.example.com/3"),
                    Link::new(13, 14, "http://www.example.com/4"),
                    Link::new(16, 17, "http://www.example.com/5"),
                    Link::new(19, 20, "http://www.example.com/6"),
                ],
            )],
            escape_apostrophes: false,
        },
        // With `escape_apostrophes`, every ASCII apostrophe is doubled.
        TestCase {
            message_json: "{  \"line\" : [ {    \"template\": \"The panda bear's bamboo was '{0}.\",    \"template_parameter\": [ {      \"display_text\": \"delicious\",      \"url\": \"http://www.example.com/0\"    } ]  } ]}",
            expected_lines: vec![test_line(
                "The panda bear's bamboo was 'delicious.",
                vec![Link::new(29, 38, "http://www.example.com/0")],
            )],
            escape_apostrophes: true,
        },
    ]
}

/// The JSON of a message with one line, "Panda {0}.", and one parameter whose
/// URL is `url`.
fn create_legal_message(url: &str) -> Dict {
    let parameter: Dict = [
        ("display_text".to_owned(), Value::from("bears")),
        ("url".to_owned(), Value::from(url)),
    ]
    .into_iter()
    .collect();
    let line: Dict = [
        ("template".to_owned(), Value::from("Panda {0}.")),
        (
            "template_parameter".to_owned(),
            Value::from(List::from([Value::from(parameter)])),
        ),
    ]
    .into_iter()
    .collect();
    [(
        "line".to_owned(),
        Value::from(List::from([Value::from(line)])),
    )]
    .into_iter()
    .collect()
}

/// `Parsing`, for each of the parameterized test cases.
#[test]
fn parsing() {
    for (index, test_case) in test_cases().into_iter().enumerate() {
        let value = Value::from_json_with(test_case.message_json, JsonOptions::CHROMIUM_EXTENSIONS);
        let Some(Value::Dict(message)) = value else {
            panic!("case {index}: the JSON does not parse as a dictionary");
        };
        let mut actual_lines = Vec::new();
        LegalMessageLine::parse(
            &TestFormatter,
            &message,
            &mut actual_lines,
            test_case.escape_apostrophes,
        );
        assert_eq!(
            test_case.expected_lines,
            actual_lines,
            "case {index}: expected {}, got {}",
            describe(&test_case.expected_lines),
            describe(&actual_lines)
        );
    }
}

#[test]
fn accepts_https_url() {
    let legal_message = create_legal_message("https://www.example.com/tos");
    let mut actual_lines = Vec::new();
    assert!(LegalMessageLine::parse(
        &TestFormatter,
        &legal_message,
        &mut actual_lines,
        false
    ));
    assert_eq!(actual_lines.len(), 1);
    let links: Vec<Link> = actual_lines
        .iter()
        .flat_map(|l| l.links().clone())
        .collect();
    assert_eq!(links, vec![Link::new(6, 11, "https://www.example.com/tos")]);
}

#[test]
fn rejects_invalid_and_disallowed_urls() {
    let disallowed_urls = [
        "",
        "not-a-valid-url",
        "http://",
        "chrome://settings/resetProfileSettings",
        "file:///etc/passwd",
        "javascript:alert(1)",
    ];
    for url in disallowed_urls {
        let legal_message = create_legal_message(url);
        let mut actual_lines = vec![test_line("existing", vec![])];
        assert!(
            !LegalMessageLine::parse(&TestFormatter, &legal_message, &mut actual_lines, false),
            "url {url:?}"
        );
        assert!(actual_lines.is_empty(), "url {url:?}");
    }
}

#[test]
fn rejects_mixed_valid_and_disallowed_urls() {
    let parameters: List = vec![
        Value::from(Dict::from([
            ("display_text".to_owned(), Value::from("bears")),
            ("url".to_owned(), Value::from("https://www.example.com/tos")),
        ])),
        Value::from(Dict::from([
            ("display_text".to_owned(), Value::from("bamboo")),
            ("url".to_owned(), Value::from("chrome://settings")),
        ])),
    ];
    let line = Dict::from([
        ("template".to_owned(), Value::from("Panda {0} and {1}.")),
        ("template_parameter".to_owned(), Value::from(parameters)),
    ]);
    let legal_message = Dict::from([(
        "line".to_owned(),
        Value::from(List::from([Value::from(line)])),
    )]);
    let mut actual_lines = vec![test_line("existing", vec![])];
    assert!(!LegalMessageLine::parse(
        &TestFormatter,
        &legal_message,
        &mut actual_lines,
        false
    ));
    assert!(actual_lines.is_empty());
}
