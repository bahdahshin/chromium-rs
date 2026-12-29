// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/legal_message_line.h` and
//! `.cc`: the lines of a legal message, with links for the template
//! parameters.
//!
//! A legal message is a JSON dictionary with a "line" list. Each line has a
//! "template", in a small subset of the ICU MessageFormat syntax, and optional
//! "template_parameter"s. Each parameter has a "display_text" and an "url". The
//! placeholders `{0}`, `{1}`, ... of the template are replaced with the display
//! texts, and each replacement becomes a [`Link`] to its URL.
//!
//! ICU MessageFormat and `base::ReplaceStringPlaceholders` are taken through
//! the [`MessageFormat`] trait. See the crate documentation.

use chromium_base::value::{Dict, Value};
use ui_gfx_s1::range::Range;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// The text formatting that the C++ takes from `base::i18n::MessageFormatter`,
/// which is ICU. No crate has it yet.
pub trait MessageFormat {
    /// `base::i18n::MessageFormatter::FormatWithNumberedArgs`. Formats
    /// `pattern` with the ICU MessageFormat syntax, where `{0}`, `{1}`, ... are
    /// replaced by `args[0]`, `args[1]`, ... Returns an empty string on failure,
    /// as the C++ does.
    fn format_with_numbered_args(&self, pattern: &str, args: &[&str]) -> String;
}

/// `base::ReplaceStringPlaceholders` for a `$1`, `$2`, ... format string, with
/// the start of each replacement in `offsets`.
///
/// The C++ function is pure string code, so it is ported here. It is not
/// strict: an invalid placeholder is dropped, and `$$` gives one `$` for
/// every `$` after the first in a run. The offsets are sorted by the index of
/// the placeholder, not by their position in `format`. Offsets are byte
/// offsets, not UTF-16 units.
pub fn replace_string_placeholders(
    format: &str,
    subst: &[String],
    offsets: &mut Vec<usize>,
) -> String {
    let mut formatted = String::with_capacity(format.len());
    // (index of the parameter, position in `formatted`), sorted by index.
    let mut r_offsets: Vec<(usize, usize)> = Vec::new();
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            formatted.push(c);
            continue;
        }
        // A placeholder prefix at the end of the string is dropped.
        let Some(next) = chars.next() else {
            continue;
        };
        if next == '$' {
            formatted.push('$');
            while chars.peek() == Some(&'$') {
                chars.next();
                formatted.push('$');
            }
            continue;
        }
        // Anything but 1 to 9 after the prefix is dropped with the prefix.
        let Some(digit) = next.to_digit(10).filter(|d| (1..=9).contains(d)) else {
            continue;
        };
        let index = (digit - 1) as usize;
        let at = r_offsets.partition_point(|(i, _)| *i <= index);
        r_offsets.insert(at, (index, formatted.len()));
        if let Some(text) = subst.get(index) {
            formatted.push_str(text);
        }
    }
    offsets.extend(r_offsets.into_iter().map(|(_, offset)| offset));
    formatted
}

/// Replaces "{0}", "{1}", ... in `template_icu` with the strings of
/// `display_texts`. Returns the message and the start of each replacement, or
/// `None` on failure. Each parameter must be used exactly once.
fn replace_template_placeholders<F: MessageFormat>(
    formatter: &F,
    template_icu: &str,
    display_texts: &[String],
) -> Option<(String, Vec<usize>)> {
    // Escape "$" -> "$$" for `replace_string_placeholders()`.
    //
    // Edge cases:
    // 1. Two or more consecutive $ characters will be incorrectly expanded.
    // 2. "${" will cause failure, because the parameter is not used exactly
    //    once. Both cases are noted in the header file.
    let template_icu_escaped = template_icu.replace('$', "$$");
    // Replace "{0}" -> "$1", "{1}" -> "$2", ... for `replace_string_placeholders`.
    let template_dollars = formatter.format_with_numbered_args(
        &template_icu_escaped,
        &["$1", "$2", "$3", "$4", "$5", "$6", "$7"],
    );
    // `format_with_numbered_args` returns an empty string on failure.
    if template_dollars.is_empty() && !template_icu.is_empty() {
        return None;
    }
    let mut offsets = Vec::new();
    let message = replace_string_placeholders(&template_dollars, display_texts, &mut offsets);
    // Each parameter must be used exactly once, so that the offsets can be
    // matched with the parameters.
    if offsets.len() != display_texts.len() {
        return None;
    }
    Some((message, offsets))
}

/// `gfx::Range(start, end)`. The C++ CHECKs that the bounds fit in 32 bits.
/// Here a bound that does not fit gives the invalid range.
fn range_of(start: usize, end: usize) -> Range {
    Range::try_new(start, end).unwrap_or_else(Range::invalid_range)
}

/// A link in a legal message line: the range of the text and the URL.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// The range of the link text in the line.
    pub range: Range,
    /// The URL of the link.
    pub url: GURL,
}

/// The links of a legal message line.
pub type Links = Vec<Link>;

impl Link {
    /// `Link(size_t start, size_t end, std::string_view url_spec)`.
    pub fn new(start: usize, end: usize, url_spec: &str) -> Self {
        Self::from_url(start, end, gurl(url_spec))
    }

    /// `Link(size_t start, size_t end, GURL url)`.
    pub fn from_url(start: usize, end: usize, url: GURL) -> Self {
        Self {
            range: range_of(start, end),
            url,
        }
    }
}

/// A line of a legal message: its text and its links.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LegalMessageLine {
    text: String,
    links: Links,
}

/// The lines of a legal message.
pub type LegalMessageLines = Vec<LegalMessageLine>;

impl LegalMessageLine {
    /// The text of the line, with the display texts in place of the
    /// placeholders.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The links of the line.
    pub fn links(&self) -> &Links {
        &self.links
    }

    /// `LegalMessageLine::Parse`. Clears `out` and parses `legal_message`.
    /// Returns false and leaves `out` empty on failure. The template parameter
    /// URLs must be valid HTTP or HTTPS URLs.
    ///
    /// Caveats:
    /// 1. '{' and '}' may be displayed by escaping them with an apostrophe.
    /// 2. Two or more consecutive dollar signs in the template string do not
    ///    expand correctly.
    /// 3. "${" anywhere in the template string is invalid.
    /// 4. "\n" can be used to separate paragraphs.
    /// 5. With `escape_apostrophes`, every ASCII apostrophe is doubled, so that
    ///    "'{0}" is not read as the start of a quoted literal.
    pub fn parse<F: MessageFormat>(
        formatter: &F,
        legal_message: &Dict,
        out: &mut LegalMessageLines,
        escape_apostrophes: bool,
    ) -> bool {
        out.clear();
        let Some(lines_list) = legal_message.get("line").and_then(Value::as_list) else {
            return true;
        };
        let mut lines = Vec::with_capacity(lines_list.len());
        for single_line in lines_list {
            let Some(line) = single_line.as_dict() else {
                return false;
            };
            let Some(parsed) = Self::parse_line(formatter, line, escape_apostrophes) else {
                return false;
            };
            lines.push(parsed);
        }
        *out = lines;
        true
    }

    /// `LegalMessageLine::ParseLine`.
    fn parse_line<F: MessageFormat>(
        formatter: &F,
        line: &Dict,
        escape_apostrophes: bool,
    ) -> Option<Self> {
        // `display_texts` are the strings that replace "{0}", "{1}", etc.
        let mut display_texts: Vec<String> = Vec::new();
        let mut links: Links = Vec::new();

        // Process all the template parameters.
        if let Some(template_parameters) = line.get("template_parameter").and_then(Value::as_list) {
            for parameter in template_parameters {
                let parameter = parameter.as_dict()?;
                let display_text = parameter.get("display_text").and_then(Value::as_str)?;
                let url = parameter.get("url").and_then(Value::as_str)?;
                let parsed_url = gurl(url);
                if !parsed_url.is_valid() || !parsed_url.scheme_is_http_or_https() {
                    return None;
                }
                display_texts.push(display_text.to_owned());
                links.push(Link::from_url(0, 0, parsed_url));
            }
        }

        // Read the template string, a small subset of the ICU message format.
        let template_icu_utf8 = line.get("template").and_then(Value::as_str)?;
        let mut template_icu = template_icu_utf8.to_owned();
        if escape_apostrophes {
            // ICU counts "'{" as the start of a quoted literal, even without a
            // closing apostrophe. Doubling every apostrophe avoids that.
            template_icu = template_icu.replace('\'', "''");
        }

        let (text, offsets) =
            replace_template_placeholders(formatter, &template_icu, &display_texts)?;

        // Fill in the range of every link.
        for ((link, offset), display_text) in links.iter_mut().zip(offsets).zip(&display_texts) {
            link.range = range_of(offset, offset.saturating_add(display_text.len()));
        }
        Some(Self { text, links })
    }
}

#[cfg(test)]
mod tests;
