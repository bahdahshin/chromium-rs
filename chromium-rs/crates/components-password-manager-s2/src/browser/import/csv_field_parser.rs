// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/import/csv_field_parser.h`
//! and `.cc`: splits one CSV row into fields.

/// `CSVFieldParser::kMaxFields`: the most fields that one row may have.
pub const MAX_FIELDS: usize = 100;

/// `CSVFieldParser::SyntaxError`: a field that is not well formed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyntaxError;

/// `CSVFieldParser`: reads the fields of one CSV row in order.
#[derive(Debug)]
pub struct CsvFieldParser<'a> {
    /// The unread part of the row. `None` once the parser has returned the
    /// last field.
    rest: Option<&'a str>,
    /// The number of past calls to [`CsvFieldParser::next_field`].
    fields_returned: usize,
}

impl<'a> CsvFieldParser<'a> {
    /// `CSVFieldParser(std::string_view row)`.
    pub fn new(row: &'a str) -> Self {
        Self {
            rest: Some(row),
            fields_returned: 0,
        }
    }

    /// `NextField()`: advances over the next comma-separated field and returns
    /// its contents, without the separator and without the enclosing quotation
    /// marks when they are present. Returns `None` when there are no more
    /// fields, and `Some(Err(SyntaxError))` for a field that is not well formed
    /// or after [`MAX_FIELDS`] fields.
    pub fn next_field(&mut self) -> Option<Result<&'a str, SyntaxError>> {
        let row = self.rest.take()?;
        if self.fields_returned >= MAX_FIELDS {
            return Some(Err(SyntaxError));
        }
        self.fields_returned += 1;

        let Some(quoted) = row.strip_prefix('"') else {
            if let Some((field, tail)) = row.split_once(',') {
                self.rest = Some(tail);
                return Some(Ok(field));
            }
            return Some(Ok(row));
        };

        let mut field = quoted;
        let mut in_quotes = true;
        for (i, read) in quoted.char_indices() {
            if in_quotes {
                if read == '"' {
                    in_quotes = false;
                }
            } else if read == ',' {
                self.rest = quoted.get(i + 1..);
                field = quoted.get(..i).unwrap_or_default();
                break;
            } else if read == '"' {
                in_quotes = true;
            } else {
                return Some(Err(SyntaxError));
            }
        }
        if in_quotes {
            return Some(Err(SyntaxError));
        }
        match field.strip_suffix('"') {
            Some(contents) => Some(Ok(contents)),
            None => Some(Err(SyntaxError)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(input: &str) -> Vec<String> {
        let mut parser = CsvFieldParser::new(input);
        let mut out = Vec::new();
        while let Some(field) = parser.next_field() {
            match field {
                Ok(f) => out.push(f.to_string()),
                Err(_) => break,
            }
        }
        out
    }

    #[test]
    fn positive() {
        let cases: Vec<(&str, &str, Vec<&str>)> = vec![
            ("empty CSV", "", vec![""]),
            ("single field", "foo", vec!["foo"]),
            ("two fields", "foo,bar", vec!["foo", "bar"]),
            ("empty string", "foo,,bar", vec!["foo", "", "bar"]),
            (
                "extra spaces",
                " alpha  beta ,  ",
                vec![" alpha  beta ", "  "],
            ),
            (
                "no ASCII printable",
                "\x07\t\x0B\x1F,$\u{a2}\u{2603}\u{24b62}",
                vec!["\x07\t\x0B\x1F", "$\u{a2}\u{2603}\u{24b62}"],
            ),
            ("escaping", "\"A\",\"B\"", vec!["A", "B"]),
            (
                "escaped separators",
                "\"A\rB\",\"B\nC\",\"C\r\nD\",\"D\n\",\",\",\",,\",\"\"\"\"",
                vec!["A\rB", "B\nC", "C\r\nD", "D\n", ",", ",,", "\"\""],
            ),
            ("empty fields", ",,gamma", vec!["", "", "gamma"]),
        ];
        for (name, input, expected) in cases {
            assert_eq!(fields(input), expected, "{name}");
            let mut parser = CsvFieldParser::new(input);
            while let Some(Ok(_)) = parser.next_field() {}
            assert_eq!(parser.next_field(), None, "{name}");
        }
    }

    #[test]
    fn just_enough_fields() {
        let input = ",".repeat(MAX_FIELDS - 1);
        let mut parser = CsvFieldParser::new(&input);
        for _ in 0..MAX_FIELDS {
            assert_eq!(parser.next_field(), Some(Ok("")));
        }
        assert_eq!(parser.next_field(), None);
    }

    #[test]
    fn negative() {
        // (name, input, index of the first failure)
        let too_many = ",".repeat(MAX_FIELDS);
        let cases: Vec<(&str, &str, usize)> = vec![
            ("unmatched quote, no text", "\"", 0),
            ("unmatched quote, comma", "j,\",", 1),
            ("unmatched quotes", "\"alpha\",\"unmatched", 1),
            ("wrong quotes", "\"a\"b\"c\",right", 0),
        ];
        for (name, input, index) in cases {
            let mut parser = CsvFieldParser::new(input);
            for _ in 0..index {
                assert!(matches!(parser.next_field(), Some(Ok(_))), "{name}");
            }
            assert_eq!(parser.next_field(), Some(Err(SyntaxError)), "{name}");
            assert_eq!(parser.next_field(), None, "{name}");
        }

        let mut parser = CsvFieldParser::new(&too_many);
        for _ in 0..MAX_FIELDS {
            assert!(matches!(parser.next_field(), Some(Ok(_))));
        }
        assert_eq!(parser.next_field(), Some(Err(SyntaxError)));
        assert_eq!(parser.next_field(), None);
    }
}
