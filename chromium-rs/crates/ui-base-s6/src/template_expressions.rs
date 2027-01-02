// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Replacement of `$i18n{key}`, `$i18nRaw{key}` and `$i18nPolymer{key}`
//! expressions. Port of `ui/base/template_expressions.{h,cc}`.
//!
//! The C++ `CHECK` and `NOTREACHED` calls are panics here, and the C++
//! `DCHECK` of the placeholder check is a `debug_assert!`.

use std::collections::BTreeMap;

use chromium_base::escape::escape_for_html;
use chromium_base::value::Dict;

/// Map of strings for template replacement in [`replace_template_expressions`].
pub type TemplateReplacements = BTreeMap<String, String>;

const LEADER: &str = "$i18n";
const KEY_OPEN: char = '{';
const KEY_CLOSE: char = '}';
const HTML_TEMPLATE_END: &str = "<!--_html_template_end_-->";
const HTML_TEMPLATE_START: &str = "<!--_html_template_start_-->";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HtmlTemplateType {
    Invalid,
    NoTemplate,
    Valid,
}

#[derive(Clone, Copy, Debug)]
struct HtmlTemplate {
    start: usize,
    length: usize,
    kind: HtmlTemplateType,
}

/// Returns `needle` as a position in `source`, searching from `from`.
fn find_from(source: &str, from: usize, needle: &str) -> Option<usize> {
    source.get(from..)?.find(needle).map(|pos| pos + from)
}

fn find_html_template(source: &str) -> HtmlTemplate {
    let Some(found) = source.find(HTML_TEMPLATE_START) else {
        return HtmlTemplate {
            start: 0,
            length: 0,
            kind: HtmlTemplateType::NoTemplate,
        };
    };
    let start = found + HTML_TEMPLATE_START.len();
    let Some(found_end) = find_from(source, start, HTML_TEMPLATE_END) else {
        // The template is not terminated.
        return HtmlTemplate {
            start,
            length: 0,
            kind: HtmlTemplateType::Invalid,
        };
    };
    let length = found_end - start;
    // A nested start marker makes the template invalid.
    let inner = source.get(start..found_end).unwrap_or("");
    let kind = if inner.contains(HTML_TEMPLATE_START) {
        HtmlTemplateType::Invalid
    } else {
        HtmlTemplateType::Valid
    };
    HtmlTemplate {
        start,
        length,
        kind,
    }
}

/// Escapes quotes, commas and backslashes for a quoted Polymer argument.
fn polymer_parameter_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for c in input.chars() {
        match c {
            '\\' => out.push_str(r"\\"),
            '\'' => out.push_str(r"\'"),
            '"' => out.push_str("&quot;"),
            ',' => out.push_str(r"\,"),
            _ => out.push(c),
        }
    }
    out
}

fn has_trailing_unescaped_backslash(text: &str) -> bool {
    let count = text.bytes().rev().take_while(|&b| b == b'\\').count();
    count % 2 == 1
}

/// Escapes a replacement for a JavaScript template literal. Returns `None`
/// if the result would contain `${`.
fn escape_for_js(input: &str, previous: Option<char>) -> Option<String> {
    let mut out = String::with_capacity(input.len() * 2);
    let mut last_was_dollar = previous == Some('$');
    for c in input.chars() {
        match c {
            // Backslashes must be escaped so that "\`" cannot become "\\`" (a
            // literal backslash followed by a live backtick) and a trailing "\"
            // cannot escape the template literal's closing backtick.
            '\\' => out.push_str(r"\\"),
            '`' => out.push_str("\\`"),
            '{' => {
                // Do not allow "${".
                if last_was_dollar {
                    return None;
                }
                out.push(c);
            }
            _ => out.push(c),
        }
        last_was_dollar = c == '$';
    }
    Some(out)
}

/// Whether this is a ChromeOS build. The C++ skips the placeholder check for
/// one key only there. This crate is built for Linux, so the flag is off.
const IS_CHROMEOS: bool = false;

/// Checks whether the replacement has an unsubstituted placeholder, such as
/// "$1".
fn has_unexpected_placeholder(key: &str, replacement: &str) -> bool {
    if IS_CHROMEOS && key == "displayResolutionText" {
        return false;
    }
    replacement
        .as_bytes()
        .windows(2)
        .any(|pair| pair.first() == Some(&b'$') && pair.get(1).is_some_and(u8::is_ascii_digit))
}

/// Port of `ReplaceTemplateExpressionsInternal`. Returns false if a key is
/// missing and `allow_missing_keys` is set, or if a JavaScript escape fails.
fn replace_internal(
    source: &str,
    replacements: &TemplateReplacements,
    is_javascript: bool,
    formatted: &mut String,
    skip_unexpected_placeholder_check: bool,
    allow_missing_keys: bool,
) -> bool {
    // Two position markers are used as cursors through the source.
    // `current_pos` follows behind the next occurrence of the leader.
    let mut current_pos = 0;
    loop {
        let Some(next_pos) = find_from(source, current_pos, LEADER) else {
            formatted.push_str(source.get(current_pos..).unwrap_or(""));
            break;
        };

        formatted.push_str(source.get(current_pos..next_pos).unwrap_or(""));
        current_pos = next_pos + LEADER.len();

        let Some(context_end) = find_from(source, current_pos, "{") else {
            panic!("$i18n expression without '{{'");
        };
        let context = source.get(current_pos..context_end).unwrap_or("");
        current_pos = context_end + KEY_OPEN.len_utf8();

        let Some(key_end) = find_from(source, current_pos, "}") else {
            panic!("$i18n expression without '}}'");
        };
        let key = source.get(current_pos..key_end).unwrap_or("");
        assert!(!key.is_empty(), "$i18n expression with an empty key");

        let Some(value) = replacements.get(key) else {
            if allow_missing_keys {
                return false;
            }
            panic!("$i18n replacement key \"{key}\" not found");
        };

        let mut replacement = match context {
            // Make the replacement HTML safe.
            "" => escape_for_html(value),
            // Pass the replacement through unchanged.
            "Raw" => value.clone(),
            // Escape quotes, commas and backslashes for '$i18nPolymer{}' use
            // (i.e. quoted).
            "Polymer" => polymer_parameter_escape(value),
            _ => panic!("Unknown context {context}"),
        };

        let after_key_pos = key_end + KEY_CLOSE.len_utf8();
        if is_javascript {
            let remaining_after_key = source.get(after_key_pos..).unwrap_or("");
            let ends_with_dollar = if replacement.is_empty() {
                formatted.ends_with('$')
            } else {
                replacement.ends_with('$')
            };
            if has_trailing_unescaped_backslash(formatted)
                || (ends_with_dollar && remaining_after_key.starts_with('{'))
            {
                return false;
            }

            // Run JS escaping last so that every backslash and backtick in the
            // final text (including those added by context escaping above) is
            // escaped exactly once for the enclosing JS template literal.
            let last = formatted.chars().next_back();
            let Some(escaped) = escape_for_js(&replacement, last) else {
                return false;
            };
            replacement = escaped;
        }

        // Replacements in Polymer WebUI may invoke JavaScript to replace string
        // placeholders. In other contexts, placeholders should already be
        // replaced.
        if !skip_unexpected_placeholder_check && context != "Polymer" {
            debug_assert!(
                !has_unexpected_placeholder(key, &replacement),
                "Dangling placeholder found in {key}"
            );
        }

        formatted.push_str(&replacement);
        current_pos = after_key_pos;
    }
    true
}

/// Converts the string values of a dictionary to a replacement map. Other
/// values are skipped.
pub fn template_replacements_from_dictionary_value(
    dictionary: &Dict,
    replacements: &mut TemplateReplacements,
) {
    for (key, value) in dictionary {
        if let Some(text) = value.as_str() {
            replacements.insert(key.clone(), text.to_string());
        }
    }
}

/// Replaces `$i18n*{foo}` in `source` with the value for `foo` in
/// `replacements`.
///
/// # Panics
///
/// Panics if a key is not found in `replacements`, if an expression is not
/// terminated, or if the context is not one of the known ones. Panics in debug
/// builds if a replacement still contains a placeholder such as "$1", unless
/// `skip_unexpected_placeholder_check` is set.
pub fn replace_template_expressions(
    source: &str,
    replacements: &TemplateReplacements,
    skip_unexpected_placeholder_check: bool,
) -> String {
    let mut formatted = String::new();
    let _ = replace_internal(
        source,
        replacements,
        false,
        &mut formatted,
        skip_unexpected_placeholder_check,
        false,
    );
    formatted
}

/// Same as [`replace_template_expressions`], but returns `None` instead of
/// panicking if a key in `source` is not found in `replacements`.
pub fn try_replace_template_expressions(
    source: &str,
    replacements: &TemplateReplacements,
    skip_unexpected_placeholder_check: bool,
) -> Option<String> {
    let mut formatted = String::new();
    if !replace_internal(
        source,
        replacements,
        false,
        &mut formatted,
        skip_unexpected_placeholder_check,
        true,
    ) {
        return None;
    }
    Some(formatted)
}

/// Replaces `$i18n*{foo}` in the HTML templates of the JavaScript `source`
/// and writes the result to `formatted`. Returns false on failure, and then
/// `formatted` is not filled in.
///
/// Only `$i18n*{...}` expressions between the HTML template markers are
/// replaced. If no template is found, `source` is copied unaltered. A key that
/// is not in `replacements` leaves a failure.
///
/// # Panics
///
/// Panics if `formatted` is not empty, and on the malformed expressions that
/// [`replace_template_expressions`] panics on.
pub fn replace_template_expressions_in_js(
    source: &str,
    replacements: &TemplateReplacements,
    formatted: &mut String,
) -> bool {
    assert!(formatted.is_empty(), "the output must start empty");
    let mut remaining = source;
    loop {
        // Replacement is only done in JS for the contents of HTML _template
        // strings.
        let current = find_html_template(remaining);

        match current.kind {
            HtmlTemplateType::Invalid => return false,
            HtmlTemplateType::NoTemplate => {
                formatted.push_str(remaining);
                return true;
            }
            HtmlTemplateType::Valid => {}
        }

        // Copy the JS before the template to the output.
        formatted.push_str(remaining.get(..current.start).unwrap_or(""));

        // Retrieve the HTML portion of the source.
        let html_end = current.start + current.length;
        let html_template = remaining.get(current.start..html_end).unwrap_or("");

        // Perform replacements with JS escaping.
        let mut formatted_html = String::new();
        if !replace_internal(
            html_template,
            replacements,
            true,
            &mut formatted_html,
            false,
            true,
        ) {
            return false;
        }

        // Append the formatted HTML template.
        formatted.push_str(&formatted_html);

        // Move to the end of the current template.
        remaining = remaining.get(html_end..).unwrap_or("");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> TemplateReplacements {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn replace_template_expressions_pieces() {
        let substitutions = map(&[("test", "word"), ("5", "number")]);

        assert_eq!("", replace_template_expressions("", &substitutions, false));
        assert_eq!(
            "word",
            replace_template_expressions("$i18n{test}", &substitutions, false)
        );
        assert_eq!(
            "number ",
            replace_template_expressions("$i18n{5} ", &substitutions, false)
        );
        assert_eq!(
            "multiple: word, number.",
            replace_template_expressions("multiple: $i18n{test}, $i18n{5}.", &substitutions, false)
        );

        assert_eq!(
            Some("word".to_string()),
            try_replace_template_expressions("$i18n{test}", &substitutions, false)
        );
        assert_eq!(
            None,
            try_replace_template_expressions("$i18n{unknown}", &substitutions, false)
        );
    }

    #[test]
    fn replace_template_expressions_consecutive_dollar_signs_pieces() {
        let substitutions = map(&[("a", "x")]);
        assert_eq!(
            "$ $$ $$$",
            replace_template_expressions("$ $$ $$$", &substitutions, false)
        );
        assert_eq!(
            "$x",
            replace_template_expressions("$$i18n{a}", &substitutions, false)
        );
        assert_eq!(
            "$$x",
            replace_template_expressions("$$$i18n{a}", &substitutions, false)
        );
        assert_eq!(
            "$i1812",
            replace_template_expressions("$i1812", &substitutions, false)
        );
    }

    #[test]
    fn replace_template_expressions_escaping() {
        let substitutions = map(&[
            ("punctuationSample", "a\"b'c<d>e&f"),
            ("htmlSample", "<div>hello</div>"),
        ]);
        assert_eq!(
            "a&quot;b&#39;c&lt;d&gt;e&amp;f",
            replace_template_expressions("$i18n{punctuationSample}", &substitutions, false)
        );
        assert_eq!(
            "&lt;div&gt;hello&lt;/div&gt;",
            replace_template_expressions("$i18n{htmlSample}", &substitutions, false)
        );
        assert_eq!(
            "multiple: &lt;div&gt;hello&lt;/div&gt;, a&quot;b&#39;c&lt;d&gt;e&amp;f.",
            replace_template_expressions(
                "multiple: $i18n{htmlSample}, $i18n{punctuationSample}.",
                &substitutions,
                false
            )
        );
    }

    #[test]
    fn replace_template_expressions_raw() {
        let substitutions = map(&[("rawSample", "<a href=\"example.com\">hello</a>")]);
        assert_eq!(
            "<a href=\"example.com\">hello</a>",
            replace_template_expressions("$i18nRaw{rawSample}", &substitutions, false)
        );
    }

    #[test]
    fn replace_template_expressions_skip_placeholder_check() {
        let substitutions = map(&[("rawSample", "$1")]);
        // Skips the check if `skip_unexpected_placeholder_check` is true.
        assert_eq!(
            "$1",
            replace_template_expressions("$i18nRaw{rawSample}", &substitutions, true)
        );
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn replace_template_expressions_placeholder_check_panics() {
        let substitutions = map(&[("rawSample", "$1")]);
        replace_template_expressions("$i18nRaw{rawSample}", &substitutions, false);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn replace_template_expressions_placeholder_check_default_panics() {
        // The default for the skip flag is false, so the check also runs here.
        let substitutions = map(&[("rawSample", "$1")]);
        replace_template_expressions("$i18nRaw{rawSample}", &substitutions, false);
    }

    #[test]
    fn replace_template_expressions_polymer_quoting() {
        let substitutions = map(&[
            ("singleSample", "don't do it"),
            ("doubleSample", "\"moo\" said the cow"),
        ]);
        // This resolves |Call('don\'t do it')| to Polymer, which is presented as
        // |don't do it| to the user.
        assert_eq!(
            "<div>[[Call('don\\'t do it')]]",
            replace_template_expressions(
                "<div>[[Call('$i18nPolymer{singleSample}')]]",
                &substitutions,
                false
            )
        );
        // This resolves |Call('\"moo\" said the cow')| to Polymer, which is
        // presented as |"moo" said the cow| to the user.
        assert_eq!(
            "<div>[[Call('&quot;moo&quot; said the cow')]]",
            replace_template_expressions(
                "<div>[[Call('$i18nPolymer{doubleSample}')]]",
                &substitutions,
                false
            )
        );
    }

    #[test]
    fn replace_template_expressions_polymer_mixed() {
        let substitutions = map(&[
            ("punctuationSample", r#"a"b'c<d>e&f,g"#),
            ("htmlSample", "<div>hello</div>"),
        ]);
        assert_eq!(
            r#"a&quot;b\'c<d>e&f\,g"#,
            replace_template_expressions("$i18nPolymer{punctuationSample}", &substitutions, false)
        );
        assert_eq!(
            "<div>hello</div>",
            replace_template_expressions("$i18nPolymer{htmlSample}", &substitutions, false)
        );
        assert_eq!(
            r#"multiple: <div>hello</div>, a&quot;b\'c<d>e&f\,g."#,
            replace_template_expressions(
                "multiple: $i18nPolymer{htmlSample}, $i18nPolymer{punctuationSample}.",
                &substitutions,
                false
            )
        );
    }

    #[test]
    fn js_no_replacement_outside_template() {
        let substitutions = map(&[("test", "word"), ("5", "number")]);

        let cases: [(&str, &str); 6] = [
            // No substitutions should occur in normal JS code.
            ("console.log('hello world');", "console.log('hello world');"),
            // Has HTML content but nothing to substitute.
            (
                concat!(
                    "Polymer({\n",
                    "  _template: html`<!--_html_template_start_-->\n",
                    "    <button on-click=\"onClick_\">Button Name</button>\n",
                    "<!--_html_template_end_-->`,\n",
                    "  is: 'foo-element',\n",
                    "  onClick_: function() { console.log('hello'); },\n",
                    "});",
                ),
                concat!(
                    "Polymer({\n",
                    "  _template: html`<!--_html_template_start_-->\n",
                    "    <button on-click=\"onClick_\">Button Name</button>\n",
                    "<!--_html_template_end_-->`,\n",
                    "  is: 'foo-element',\n",
                    "  onClick_: function() { console.log('hello'); },\n",
                    "});",
                ),
            ),
            // Basic substitution with template on 1 line.
            (
                concat!(
                    "Polymer({\n",
                    "  _template: html`<!--_html_template_start_-->\n",
                    "<div>$i18n{test}</div><!--_html_template_end_-->`,\n",
                    "  is: 'foo-element',\n",
                    "});",
                ),
                concat!(
                    "Polymer({\n",
                    "  _template: html`<!--_html_template_start_-->\n",
                    "<div>word</div><!--_html_template_end_-->`,\n",
                    "  is: 'foo-element',\n",
                    "});",
                ),
            ),
            // No replacement if start/end comments are missing.
            (
                concat!(
                    "Polymer({\n",
                    "  _template: html`<div>$i18n{test}</div>`,\n",
                    "  is: 'foo-element',\n",
                    "});",
                ),
                concat!(
                    "Polymer({\n",
                    "  _template: html`<div>$i18n{test}</div>`,\n",
                    "  is: 'foo-element',\n",
                    "});",
                ),
            ),
            // No replacement outside start/end comments, even if inside the
            // HTML _template string.
            (
                concat!(
                    "Polymer({\n",
                    "  _template: $i18n{test} html`$i18n{5}<!--_html_template_start_-->",
                    "<div>Hello</div><!--_html_template_end_-->$i18n{test}`,\n",
                    "  is: 'foo-element',\n",
                    "});",
                ),
                concat!(
                    "Polymer({\n",
                    "  _template: $i18n{test} html`$i18n{5}<!--_html_template_start_-->",
                    "<div>Hello</div><!--_html_template_end_-->$i18n{test}`,\n",
                    "  is: 'foo-element',\n",
                    "});",
                ),
            ),
            // Only the first $i18n{...} should be substituted, since the second
            // is not in the HTML template string.
            (
                concat!(
                    "Polymer({\n",
                    "  _template: html`\n",
                    "<!--_html_template_start_-->\n",
                    "    <button on-click=\"onClick_\">$i18n{test}</button>\n",
                    "<!--_html_template_end_-->\n",
                    "  `,\n",
                    "  is: 'foo-element',\n",
                    "  onClick_: function() { console.log($i18n{5}); },\n",
                    "});",
                ),
                concat!(
                    "Polymer({\n",
                    "  _template: html`\n",
                    "<!--_html_template_start_-->\n",
                    "    <button on-click=\"onClick_\">word</button>\n",
                    "<!--_html_template_end_-->\n",
                    "  `,\n",
                    "  is: 'foo-element',\n",
                    "  onClick_: function() { console.log($i18n{5}); },\n",
                    "});",
                ),
            ),
        ];

        for (js_in, expected_out) in cases {
            let mut formatted = String::new();
            assert!(replace_template_expressions_in_js(
                js_in,
                &substitutions,
                &mut formatted
            ));
            assert_eq!(expected_out, formatted);
        }

        // Test case with multiple valid substitutions.
        let js_in = concat!(
            "Polymer({\n",
            "  _template: html`\n",
            "<!--_html_template_start_-->\n",
            "    <button on-click=\"onClick_\">$i18n{test}</button>\n",
            "    <span>$i18n{5}</span>\n",
            "<!--_html_template_end_-->\n",
            "  `,\n",
            "  is: 'foo-element',\n",
            "  onClick_: function() { console.log('hello'); },\n",
            "});",
        );
        let expected = concat!(
            "Polymer({\n",
            "  _template: html`\n",
            "<!--_html_template_start_-->\n",
            "    <button on-click=\"onClick_\">word</button>\n",
            "    <span>number</span>\n",
            "<!--_html_template_end_-->\n",
            "  `,\n",
            "  is: 'foo-element',\n",
            "  onClick_: function() { console.log('hello'); },\n",
            "});",
        );
        let mut formatted = String::new();
        assert!(replace_template_expressions_in_js(
            js_in,
            &substitutions,
            &mut formatted
        ));
        assert_eq!(expected, formatted);
    }

    #[test]
    fn js_replacements_escape() {
        let substitutions = map(&[
            (
                "backtickSample",
                "`, attached: function() { alert(1); },_template: html`",
            ),
            ("dollarSignSample", "5$"),
            ("punctuationSample", "a\"b'c<d>e&f"),
            ("htmlSample", "<div>hello</div>"),
            (
                "backslashBacktickSample",
                "\\`, extra: function() { sample(); }, _template: html\\`",
            ),
            ("doubleBackslashBacktickSample", "\\\\`sample"),
            ("trailingBackslashSample", "C:\\Users\\sample\\Downloads\\"),
            ("leadingBacktickSample", "`suffix"),
            ("escapedBraceSample", "$\\{sample}"),
            ("normalUrlSample", "https://example.com/help?a=1&b=2"),
            ("emptySample", ""),
            (
                "rawLinkSample",
                "<a href=\"https://example.com/?p=a\\b`c\">\\`link\\`</a>\\",
            ),
        ]);

        let cases: [(&str, &str); 4] = [
            // Substitution with a backtick in the replacement.
            (
                concat!(
                    "Polymer({\n",
                    "  _template: html`\n",
                    "<!--_html_template_start_-->\n",
                    "    <span>\n",
                    "      $i18n{backtickSample}\n",
                    "    </span>\n",
                    "    <button on-click=\"onClick_\">Button</button>\n",
                    "<!--_html_template_end_-->\n",
                    "  `,\n",
                    "  is: 'foo-element',\n",
                    "  onClick_: function() { console.log('hello'); },\n",
                    "});",
                ),
                concat!(
                    "Polymer({\n",
                    "  _template: html`\n",
                    "<!--_html_template_start_-->\n",
                    "    <span>\n",
                    "      \\`, attached: function() { alert(1); },_template: html\\`\n",
                    "    </span>\n",
                    "    <button on-click=\"onClick_\">Button</button>\n",
                    "<!--_html_template_end_-->\n",
                    "  `,\n",
                    "  is: 'foo-element',\n",
                    "  onClick_: function() { console.log('hello'); },\n",
                    "});",
                ),
            ),
            // Backtick in one replacement, HTML escapes in other replacements.
            // Class based syntax.
            (
                concat!(
                    "class FooElement extends PolymerElement {\n",
                    "  static get template() {\n",
                    "    return html`<!--_html_template_start_--><span>\n",
                    "      $i18n{backtickSample}\n",
                    "    </span>\n",
                    "    <button on-click=\"onClick_\">\n",
                    "      $i18n{punctuationSample}.\n",
                    "    </button>\n",
                    "    <div>$i18n{htmlSample}</div><!--_html_template_end_-->`;\n",
                    "  }\n",
                    "  static get is() {\n",
                    "    return 'foo-element';\n",
                    "  }\n",
                    "  onClick_() { console.log('hello'); }\n",
                    "};",
                ),
                concat!(
                    "class FooElement extends PolymerElement {\n",
                    "  static get template() {\n",
                    "    return html`<!--_html_template_start_--><span>\n",
                    "      \\`, attached: function() { alert(1); },_template: html\\`\n",
                    "    </span>\n",
                    "    <button on-click=\"onClick_\">\n",
                    "      a&quot;b&#39;c&lt;d&gt;e&amp;f.\n",
                    "    </button>\n",
                    "    <div>&lt;div&gt;hello&lt;/div&gt;</div>",
                    "<!--_html_template_end_-->`;\n",
                    "  }\n",
                    "  static get is() {\n",
                    "    return 'foo-element';\n",
                    "  }\n",
                    "  onClick_() { console.log('hello'); }\n",
                    "};",
                ),
            ),
            // A '$' that is not followed by '{' is replaced correctly.
            (
                concat!(
                    "Polymer({\n",
                    "  _template: html`\n",
                    "<!--_html_template_start_-->\n",
                    "    <div>Price is: $i18n{dollarSignSample}</div>\n",
                    "<!--_html_template_end_-->\n",
                    "  `,\n",
                    "  is: 'foo-element',\n",
                    "});",
                ),
                concat!(
                    "Polymer({\n",
                    "  _template: html`\n",
                    "<!--_html_template_start_-->\n",
                    "    <div>Price is: 5$</div>\n",
                    "<!--_html_template_end_-->\n",
                    "  `,\n",
                    "  is: 'foo-element',\n",
                    "});",
                ),
            ),
            // Backslash and double-backslash preceding backtick in standard and
            // raw replacements.
            (
                concat!(
                    "export function getHtml() {\n",
                    "  return html`<!--_html_template_start_-->\n",
                    "    <a href=\"$i18n{backslashBacktickSample}\">Link</a>\n",
                    "    <span>$i18n{doubleBackslashBacktickSample}</span>\n",
                    "    <div>$i18nRaw{rawLinkSample}</div>\n",
                    "<!--_html_template_end_-->`;\n",
                    "}",
                ),
                concat!(
                    "export function getHtml() {\n",
                    "  return html`<!--_html_template_start_-->\n",
                    "    <a href=\"\\\\\\`, extra: function() { sample(); }, _template: ",
                    "html\\\\\\`\">Link</a>\n",
                    "    <span>\\\\\\\\\\`sample</span>\n",
                    "    <div><a href=\"https://example.com/?p=a\\\\b\\`c\">",
                    "\\\\\\`link\\\\\\`</a>\\\\</div>\n",
                    "<!--_html_template_end_-->`;\n",
                    "}",
                ),
            ),
        ];

        for (js_in, expected_out) in cases {
            let mut formatted = String::new();
            assert!(replace_template_expressions_in_js(
                js_in,
                &substitutions,
                &mut formatted
            ));
            assert_eq!(expected_out, formatted);
        }
    }

    #[test]
    fn js_replacements_escape_windows_paths_and_adjacent_expressions() {
        let substitutions = map(&[
            (
                "backtickSample",
                "`, attached: function() { alert(1); },_template: html`",
            ),
            ("dollarSignSample", "5$"),
            ("normalUrlSample", "https://example.com/help?a=1&b=2"),
            ("trailingBackslashSample", "C:\\Users\\sample\\Downloads\\"),
            ("leadingBacktickSample", "`suffix"),
            ("escapedBraceSample", "$\\{sample}"),
            ("emptySample", ""),
        ]);

        let js_in = concat!(
            "export function getHtml() {\n",
            "  return html`<!--_html_template_start_-->\n",
            "    ${cond ? html`$i18n{trailingBackslashSample}` : ''}\n",
            "    <div title=\"${i18n('$i18n{trailingBackslashSample}')}\">",
            "$i18n{normalUrlSample}</div>\n",
            "    <div>$i18n{trailingBackslashSample}$i18n{leadingBacktickSample}",
            "</div>\n",
            "    <div>$i18n{trailingBackslashSample}$i18n{dollarSignSample}</div>\n",
            "    <div>\\\\$i18n{dollarSignSample}</div>\n",
            "    <div>$i18n{escapedBraceSample}</div>\n",
            "    <div>$$i18n{emptySample}</div>\n",
            "    <div>$i18n{dollarSignSample}${this.unit}</div>\n",
            "    <div>$i18n{trailingBackslashSample}${this.unit}</div>\n",
            "<!--_html_template_end_-->`;\n",
            "}",
        );
        let expected = concat!(
            "export function getHtml() {\n",
            "  return html`<!--_html_template_start_-->\n",
            "    ${cond ? html`C:\\\\Users\\\\sample\\\\Downloads\\\\` : ''}\n",
            "    <div title=\"${i18n('C:\\\\Users\\\\sample\\\\Downloads\\\\')}\">",
            "https://example.com/help?a=1&amp;b=2</div>\n",
            "    <div>C:\\\\Users\\\\sample\\\\Downloads\\\\\\`suffix</div>\n",
            "    <div>C:\\\\Users\\\\sample\\\\Downloads\\\\5$</div>\n",
            "    <div>\\\\5$</div>\n",
            "    <div>$\\\\{sample}</div>\n",
            "    <div>$</div>\n",
            "    <div>5$${this.unit}</div>\n",
            "    <div>C:\\\\Users\\\\sample\\\\Downloads\\\\${this.unit}</div>\n",
            "<!--_html_template_end_-->`;\n",
            "}",
        );
        let mut formatted = String::new();
        assert!(replace_template_expressions_in_js(
            js_in,
            &substitutions,
            &mut formatted
        ));
        assert_eq!(expected, formatted);
    }

    #[test]
    fn js_replacements_error() {
        let substitutions = map(&[
            ("test", "${foo + bar}"),
            ("testEscapedDollar", r"\${foo + bar}"),
            ("testa", "5$"),
            ("testaEscaped", r"5\$"),
            ("testb", "{a + b}"),
            ("empty", ""),
        ]);

        // All these cases should fail.
        let cases: [&str; 20] = [
            // Nested templates not allowed.
            concat!(
                "class FooElement extends PolymerElement {\n",
                "  static get template() { return html`\n",
                "<!--_html_template_start_-->\n",
                "    _template: html`\n",
                "<!--_html_template_start_-->\n",
                "      <span>Hello</span>\n",
                "<!--_html_template_end_-->\n",
                "    `,\n",
                "    <div>World</div>\n",
                "<!--_html_template_end_-->\n",
                "  `;}\n",
                "  static get is() { return 'foo-element'; }\n",
                "};",
            ),
            // 2 starts, one end.
            concat!(
                "Polymer({\n",
                "  _template: html`\n",
                "<!--_html_template_start_-->\n",
                "  _template: html`\n",
                "<!--_html_template_start_-->\n",
                "    <span>Hello</span>\n",
                "    <div>World</div>\n",
                "<!--_html_template_end_-->\n",
                "  `,\n",
                "  is: 'foo-element',\n",
                "});",
            ),
            // Replacement contains "${".
            concat!(
                "class FooElement extends PolymerElement {\n",
                "  static get template() { return html`\n",
                "<!--_html_template_start_-->\n",
                "    <div>$i18n{test}</div>\n",
                "<!--_html_template_end_-->`;\n",
                "  }\n",
                "  static get is() { return 'foo-element'; }\n",
                "};",
            ),
            // 2 replacements, when combined, create "${".
            concat!(
                "Polymer({\n",
                "  _template: html`\n",
                "<!--_html_template_start_-->\n",
                "    <div>$i18n{testa}$i18n{testb}</div>\n",
                "<!--_html_template_end_-->\n",
                "  `,\n",
                "  is: 'foo-element',\n",
                "});",
            ),
            // Replacement, when combined with content preceding it, creates "${".
            concat!(
                "class FooElement extends PolymerElement {\n",
                "  static get template() { return html`\n",
                "<!--_html_template_start_-->\n",
                "    <div>Price is: $$i18n{testb}</div>\n",
                "<!--_html_template_end_-->\n",
                "  `;}\n",
                "  static get is() {return 'foo-element'; }\n",
                "};",
            ),
            // HTML _template string is not terminated.
            concat!(
                "Polymer({\n",
                "  _template: html`\n",
                "<!--_html_template_start_-->\n",
                "    <div>Price is: $i18n{testa}</div>\n",
                "<!--_html_template_not_end-->\n",
                "  is: 'foo-element',\n",
                "});",
            ),
            // Replacement contains "\${".
            concat!(
                "export function getHtml() {\n",
                "  return html`<!--_html_template_start_-->\n",
                "    <div>$i18n{testEscapedDollar}</div>\n",
                "<!--_html_template_end_-->`;\n",
                "}",
            ),
            // 2 replacements with trailing "\$" and leading "{" create "\\${".
            concat!(
                "export function getHtml() {\n",
                "  return html`<!--_html_template_start_-->\n",
                "    <div>$i18n{testaEscaped}$i18n{testb}</div>\n",
                "<!--_html_template_end_-->`;\n",
                "}",
            ),
            // Replacement ending with '$' and followed by '{' in template content.
            concat!(
                "export function getHtml() {\n",
                "  return html`<!--_html_template_start_-->\n",
                "    <div>Price is: $i18n{testa}{a + b}</div>\n",
                "<!--_html_template_end_-->`;\n",
                "}",
            ),
            // Replacement ending with '\$' and followed by '{' in template content.
            concat!(
                "export function getHtml() {\n",
                "  return html`<!--_html_template_start_-->\n",
                "    <div>Price is: $i18n{testaEscaped}{a + b}</div>\n",
                "<!--_html_template_end_-->`;\n",
                "}",
            ),
            // Empty replacement between a literal '$' and a following '{'.
            concat!(
                "export function getHtml() {\n",
                "  return html`<!--_html_template_start_-->\n",
                "    <div>Price is: $$i18n{empty}{a + b}</div>\n",
                "<!--_html_template_end_-->`;\n",
                "}",
            ),
            // Two empty replacements between a literal '$' and a following '{'.
            concat!(
                "export function getHtml() {\n",
                "  return html`<!--_html_template_start_-->\n",
                "    <div>Price is: $$i18n{empty}$i18n{empty}{a + b}</div>\n",
                "<!--_html_template_end_-->`;\n",
                "}",
            ),
            // Empty replacement after a '$' ending replacement and before '{'.
            concat!(
                "export function getHtml() {\n",
                "  return html`<!--_html_template_start_-->\n",
                "    <div>Price is: $i18n{testa}$i18n{empty}{a + b}</div>\n",
                "<!--_html_template_end_-->`;\n",
                "}",
            ),
            // Odd number of trailing backslashes immediately preceding $i18n.
            concat!(
                "export function getHtml() {\n",
                "  return html`<!--_html_template_start_-->\n",
                "    <div>\\$i18n{testa}</div>\n",
                "<!--_html_template_end_-->`;\n",
                "}",
            ),
            // Three backslashes preceding $i18n.
            concat!(
                "export function getHtml() {\n",
                "  return html`<!--_html_template_start_-->\n",
                "    <div>\\\\\\$i18n{testa}</div>\n",
                "<!--_html_template_end_-->`;\n",
                "}",
            ),
            // Odd backslash with an empty replacement.
            concat!(
                "export function getHtml() {\n",
                "  return html`<!--_html_template_start_-->\n",
                "    <div>\\$i18n{empty}</div>\n",
                "<!--_html_template_end_-->`;\n",
                "}",
            ),
            // Polymer replacement containing "${".
            concat!(
                "Polymer({\n",
                "  _template: html`<!--_html_template_start_-->\n",
                "    <div>[[Call('$i18nPolymer{test}')]]</div>\n",
                "<!--_html_template_end_-->`,\n",
                "});",
            ),
            // Polymer replacement containing "\${".
            concat!(
                "Polymer({\n",
                "  _template: html`<!--_html_template_start_-->\n",
                "    <div>[[Call('$i18nPolymer{testEscapedDollar}')]]</div>\n",
                "<!--_html_template_end_-->`,\n",
                "});",
            ),
            // A replacement key that is not known fails.
            concat!(
                "Polymer({\n",
                "  _template: html`<!--_html_template_start_-->\n",
                "    <div>$i18n{unknownKey}</div>\n",
                "<!--_html_template_end_-->`,\n",
                "});",
            ),
            // A template that is never closed with the end marker.
            concat!(
                "Polymer({\n",
                "  _template: html`<!--_html_template_start_-->\n",
                "    <div>$i18n{test}</div>\n",
            ),
        ];

        for js_in in cases {
            let mut formatted = String::new();
            assert!(
                !replace_template_expressions_in_js(js_in, &substitutions, &mut formatted),
                "expected failure for {js_in:?}"
            );
        }
    }

    #[test]
    fn js_multiple_templates() {
        let substitutions = map(&[("test", "word"), ("5", "number")]);

        let cases: [(&str, &str); 7] = [
            // Only the second template has substitutions.
            (
                concat!(
                    "Polymer({\n",
                    "  _template: html`<!--_html_template_start_-->\n",
                    "    <div>Hello</div>\n",
                    "<!--_html_template_end_-->`,\n",
                    "  is: 'foo-element',\n",
                    "});",
                    "Polymer({\n",
                    "  _template: html`<!--_html_template_start_-->\n",
                    "    <div>$i18n{5}$i18n{test}</div>\n",
                    "<!--_html_template_end_-->`,\n",
                    "  is: 'bar-element',\n",
                    "});",
                ),
                concat!(
                    "Polymer({\n",
                    "  _template: html`<!--_html_template_start_-->\n",
                    "    <div>Hello</div>\n",
                    "<!--_html_template_end_-->`,\n",
                    "  is: 'foo-element',\n",
                    "});",
                    "Polymer({\n",
                    "  _template: html`<!--_html_template_start_-->\n",
                    "    <div>numberword</div>\n",
                    "<!--_html_template_end_-->`,\n",
                    "  is: 'bar-element',\n",
                    "});",
                ),
            ),
            // 2 templates, both with substitutions.
            (
                concat!(
                    "Polymer({\n",
                    "  _template: html`<!--_html_template_start_-->\n",
                    "    <div>$i18n{test}</div>\n",
                    "<!--_html_template_end_-->`,\n",
                    "  is: 'foo-element',\n",
                    "});",
                    "Polymer({\n",
                    "  _template: html`<!--_html_template_start_-->\n",
                    "    <div>$i18n{5}</div>\n",
                    "<!--_html_template_end_-->`,\n",
                    "  is: 'bar-element',\n",
                    "});",
                ),
                concat!(
                    "Polymer({\n",
                    "  _template: html`<!--_html_template_start_-->\n",
                    "    <div>word</div>\n",
                    "<!--_html_template_end_-->`,\n",
                    "  is: 'foo-element',\n",
                    "});",
                    "Polymer({\n",
                    "  _template: html`<!--_html_template_start_-->\n",
                    "    <div>number</div>\n",
                    "<!--_html_template_end_-->`,\n",
                    "  is: 'bar-element',\n",
                    "});",
                ),
            ),
            // 2 class based templates.
            (
                concat!(
                    "class FooElement extends PolymerElement {\n",
                    "  static get template() {\n",
                    "    return html`<!--_html_template_start_-->\n",
                    "      <div>$i18n{test}</div>\n",
                    "<!--_html_template_end_-->`;\n",
                    "  }\n",
                    "  static get is() {\n",
                    "    return 'foo-element';\n",
                    "  }\n",
                    "};\n",
                    "class BarElement extends PolymerElement {\n",
                    "  static get template() {\n",
                    "    return html`<!--_html_template_start_-->\n",
                    "      <div>$i18n{5}</div>\n",
                    "<!--_html_template_end_-->`;\n",
                    "  }\n",
                    "  static get is() {\n",
                    "    return 'bar-element';\n",
                    "  }\n",
                    "};",
                ),
                concat!(
                    "class FooElement extends PolymerElement {\n",
                    "  static get template() {\n",
                    "    return html`<!--_html_template_start_-->\n",
                    "      <div>word</div>\n",
                    "<!--_html_template_end_-->`;\n",
                    "  }\n",
                    "  static get is() {\n",
                    "    return 'foo-element';\n",
                    "  }\n",
                    "};\n",
                    "class BarElement extends PolymerElement {\n",
                    "  static get template() {\n",
                    "    return html`<!--_html_template_start_-->\n",
                    "      <div>number</div>\n",
                    "<!--_html_template_end_-->`;\n",
                    "  }\n",
                    "  static get is() {\n",
                    "    return 'bar-element';\n",
                    "  }\n",
                    "};",
                ),
            ),
            // One element has no UI.
            (
                concat!(
                    "Polymer({\n",
                    "  _template: null,\n",
                    "  is: 'bar-element',\n",
                    "});\n",
                    "Polymer({\n",
                    "  _template: html`\n",
                    "<!--_html_template_start_-->\n",
                    "    <button on-click=\"onClick_\">$i18n{test}</button>\n",
                    "<!--_html_template_end_-->\n",
                    "  `,\n",
                    "  is: 'foo-element',\n",
                    "  onClick_: function() { console.log('hello'); },\n",
                    "});",
                ),
                concat!(
                    "Polymer({\n",
                    "  _template: null,\n",
                    "  is: 'bar-element',\n",
                    "});\n",
                    "Polymer({\n",
                    "  _template: html`\n",
                    "<!--_html_template_start_-->\n",
                    "    <button on-click=\"onClick_\">word</button>\n",
                    "<!--_html_template_end_-->\n",
                    "  `,\n",
                    "  is: 'foo-element',\n",
                    "  onClick_: function() { console.log('hello'); },\n",
                    "});",
                ),
            ),
            // One element only has a template (e.g. style), with class based
            // syntax.
            (
                concat!(
                    "class StyleElement extends PolymerElement {\n",
                    "  static get template() {return html`<!--_html_template_start_-->\n",
                    "<div></div><!--_html_template_end_-->`;}\n",
                    "};\n",
                    "class FooElement extends PolymerElement {\n",
                    "  static get template() {\n",
                    "    return html`<!--_html_template_start_-->\n",
                    "      <button on-click=\"onClick_\">$i18n{test}</button>\n",
                    "    <!--_html_template_end_-->`;\n",
                    "  }\n",
                    "  static get is() { return 'foo-element'; }\n",
                    "  onClick_() { console.log('hello'); }\n",
                    "};",
                ),
                concat!(
                    "class StyleElement extends PolymerElement {\n",
                    "  static get template() {return html`<!--_html_template_start_-->\n",
                    "<div></div><!--_html_template_end_-->`;}\n",
                    "};\n",
                    "class FooElement extends PolymerElement {\n",
                    "  static get template() {\n",
                    "    return html`<!--_html_template_start_-->\n",
                    "      <button on-click=\"onClick_\">word</button>\n",
                    "    <!--_html_template_end_-->`;\n",
                    "  }\n",
                    "  static get is() { return 'foo-element'; }\n",
                    "  onClick_() { console.log('hello'); }\n",
                    "};",
                ),
            ),
            // 2 minified templates, both with substitutions.
            (
                concat!(
                    "Polymer({_template:html`<!--_html_template_start_--><div>$i18n{test}",
                    "</div><!--_html_template_end_-->`,is:'foo-element',}); ",
                    "Polymer({_template:html`<!--_html_template_start_--><div>$i18n{5}",
                    "</div><!--_html_template_end_-->`,is:'bar-element',});",
                ),
                concat!(
                    "Polymer({_template:html`<!--_html_template_start_--><div>word</div>",
                    "<!--_html_template_end_-->`,is:'foo-element',}); ",
                    "Polymer({_template:html`<!--_html_template_start_--><div>number</div>",
                    "<!--_html_template_end_-->`,is:'bar-element',});",
                ),
            ),
            (
                concat!(
                    "class FooElement extends PolymerElement {",
                    "static get template(){return html`<!--_html_template_start_-->",
                    "<div>$i18n{test}</div><!--_html_template_end_-->`;} ",
                    "static get is(){return 'foo-element';}};\n",
                    "Polymer({_template:html`<!--_html_template_start_--><div>$i18n{5}",
                    "</div><!--_html_template_end_-->`,is:'bar-element',});",
                ),
                concat!(
                    "class FooElement extends PolymerElement {",
                    "static get template(){return html`<!--_html_template_start_-->",
                    "<div>word</div><!--_html_template_end_-->`;} ",
                    "static get is(){return 'foo-element';}};\n",
                    "Polymer({_template:html`<!--_html_template_start_--><div>number</div>",
                    "<!--_html_template_end_-->`,is:'bar-element',});",
                ),
            ),
        ];

        for (js_in, expected_out) in cases {
            let mut formatted = String::new();
            assert!(replace_template_expressions_in_js(
                js_in,
                &substitutions,
                &mut formatted
            ));
            assert_eq!(expected_out, formatted);
        }
    }

    #[test]
    fn replace_template_expressions_polymer_quoting_js() {
        let substitutions = map(&[
            ("quotesAndCommas", r#"don't "moo", they said"#),
            ("backslashes", r"\ \\ \n \r \t \b \f \0"),
            ("backticks", r"say `hello` and \`world\`"),
        ]);

        let cases: [(&str, &str); 3] = [
            // quotesAndCommas
            (
                r#"<!--_html_template_start_-->
       <div>[[Call('$i18nPolymer{quotesAndCommas}')]]</div>
       <!--_html_template_end_-->"#,
                r#"<!--_html_template_start_-->
       <div>[[Call('don\\'t &quot;moo&quot;\\, they said')]]</div>
       <!--_html_template_end_-->"#,
            ),
            // backslashes
            (
                r#"<!--_html_template_start_-->
       <div>[[Call('$i18nPolymer{backslashes}')]]</div>
       <!--_html_template_end_-->"#,
                r#"<!--_html_template_start_-->
       <div>[[Call('\\\\ \\\\\\\\ \\\\n \\\\r \\\\t \\\\b \\\\f \\\\0')]]</div>
       <!--_html_template_end_-->"#,
            ),
            // backticks and backslash-backticks
            (
                r#"<!--_html_template_start_-->
       <div>[[Call('$i18nPolymer{backticks}')]]</div>
       <!--_html_template_end_-->"#,
                r#"<!--_html_template_start_-->
       <div>[[Call('say \`hello\` and \\\\\`world\\\\\`')]]</div>
       <!--_html_template_end_-->"#,
            ),
        ];

        for (js_in, expected_out) in cases {
            let mut formatted = String::new();
            assert!(replace_template_expressions_in_js(
                js_in,
                &substitutions,
                &mut formatted
            ));
            assert_eq!(expected_out, formatted);
        }
    }

    #[test]
    fn template_replacements_from_dictionary_keeps_only_strings() {
        let mut dict = Dict::new();
        dict.insert(
            "a".to_string(),
            chromium_base::value::Value::String("x".into()),
        );
        dict.insert("b".to_string(), chromium_base::value::Value::Int(3));
        let mut replacements = TemplateReplacements::new();
        template_replacements_from_dictionary_value(&dict, &mut replacements);
        assert_eq!(map(&[("a", "x")]), replacements);
    }
}
