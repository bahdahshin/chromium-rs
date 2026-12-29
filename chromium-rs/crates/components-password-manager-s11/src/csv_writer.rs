// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/export/csv_writer.h` and
//! `.cc`.

use std::collections::BTreeMap;

/// Encapsulates formatting and outputting values to a CSV file row by row.
/// Takes care of escaping and adding the appropriate separators.
struct CsvFormatter<'a> {
    output: &'a mut String,
    at_beginning_of_line: bool,
}

impl<'a> CsvFormatter<'a> {
    fn new(output: &'a mut String) -> Self {
        Self {
            output,
            at_beginning_of_line: true,
        }
    }

    /// Escapes the `raw_value` if needed, adds a field separator unless we are
    /// at the beginning of a line, and appends the escaped value to the output.
    fn append_value(&mut self, raw_value: &str) {
        // Append the field separator unless this is the first field on the line.
        if !self.at_beginning_of_line {
            self.output.push(',');
        }
        self.at_beginning_of_line = false;

        // Fields containing line breaks (CRLF), double quotes, and commas should
        // be enclosed in double-quotes. If double-quotes are used to enclose
        // fields, then double-quotes appearing inside a field must be escaped by
        // preceding them with another double quote.
        if raw_value.contains(['\r', '\n', '"', ',']) {
            self.output.push('"');
            self.output.push_str(&raw_value.replace('"', "\"\""));
            self.output.push('"');
        } else {
            self.output.push_str(raw_value);
        }
    }

    /// Appends the EOL terminator to the output. The Linux and ChromeOS line
    /// ending is used; the Windows `\r\n` is not ported.
    fn end_line(&mut self) {
        self.output.push('\n');
        self.at_beginning_of_line = true;
    }
}

/// Writes tabular data into CSV (Comma Separated Values) format as defined in
/// RFC 4180. The CSV representation is written into `csv`, which is first
/// cleared. The first line contains `column_names`, followed by one line per
/// element of `records`. Missing values are written as empty fields.
pub fn write_csv(column_names: &[String], records: &[BTreeMap<String, String>], csv: &mut String) {
    csv.clear();
    let mut formatter = CsvFormatter::new(csv);

    // Append header row.
    for column_name in column_names {
        formatter.append_value(column_name);
    }
    formatter.end_line();

    // Append every other data record row.
    for row in records {
        for column_name in column_names {
            match row.get(column_name) {
                Some(value) => formatter.append_value(value),
                None => formatter.append_value(""),
            }
        }
        formatter.end_line();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EOL: &str = "\n";

    fn columns(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    fn record(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn fixture() -> Vec<String> {
        columns(&["foo", "bar"])
    }

    #[test]
    fn empty_data() {
        let mut result = String::new();
        write_csv(&[], &[], &mut result);
        assert_eq!(EOL, result);
    }

    #[test]
    fn output_argument_is_overwritten() {
        let mut result = "this text should get erased".to_string();
        write_csv(&[], &[], &mut result);
        assert_eq!(EOL, result);
    }

    #[test]
    fn single_column() {
        let column_names = columns(&["foo"]);
        let records = vec![record(&[("foo", "alpha")]), record(&[("foo", "beta")])];
        let mut result = String::new();
        write_csv(&column_names, &records, &mut result);
        assert_eq!(format!("foo{EOL}alpha{EOL}beta{EOL}"), result);
    }

    #[test]
    fn header_only() {
        let mut result = String::new();
        write_csv(&fixture(), &[], &mut result);
        assert_eq!(format!("foo,bar{EOL}"), result);
    }

    #[test]
    fn header_and_simple_records() {
        let column_names = columns(&["foo", "bar", "baz"]);
        let records = vec![
            record(&[("foo", "alpha"), ("bar", "beta"), ("baz", "gamma")]),
            record(&[("foo", "delta"), ("bar", "epsilon"), ("baz", "zeta")]),
        ];
        let mut result = String::new();
        write_csv(&column_names, &records, &mut result);
        assert_eq!(
            format!("foo,bar,baz{EOL}alpha,beta,gamma{EOL}delta,epsilon,zeta{EOL}"),
            result
        );
    }

    #[test]
    fn extra_spaces_are_preserved() {
        let records = vec![record(&[("foo", " alpha  beta "), ("bar", "  ")])];
        let mut result = String::new();
        write_csv(&fixture(), &records, &mut result);
        assert_eq!(format!("foo,bar{EOL} alpha  beta ,  {EOL}"), result);
    }

    #[test]
    fn characters_outside_ascii_printable_are_preserved_verbatim() {
        // Characters below 0x20: bell, horizontal tab, vertical tab, unit
        // separator.
        // Unicode code points having 1..4 byte UTF-8 representation: dollar sign
        // (U+0024), cent sign (U+00A2), snowman (U+2603), Han character U+24B62.
        let records = vec![record(&[
            ("foo", "\x07\t\x0B\x1F"),
            ("bar", "$\u{a2}\u{2603}\u{24b62}"),
        ])];
        let mut result = String::new();
        write_csv(&fixture(), &records, &mut result);
        assert_eq!(
            format!("foo,bar{EOL}\x07\t\x0B\x1F,$\u{a2}\u{2603}\u{24b62}{EOL}"),
            result
        );
    }

    #[test]
    fn value_with_separators_is_enclosed_in_double_quotes() {
        let records = vec![
            record(&[("foo", "A\rB"), ("bar", "B\nC")]),
            record(&[("foo", "C\r\nD"), ("bar", "D\n")]),
            record(&[("foo", ","), ("bar", ",,")]),
        ];
        let mut result = String::new();
        write_csv(&fixture(), &records, &mut result);
        assert_eq!(
            format!("foo,bar{EOL}\"A\rB\",\"B\nC\"{EOL}\"C\r\nD\",\"D\n\"{EOL}\",\",\",,\"{EOL}"),
            result
        );
    }

    #[test]
    fn double_quotes_in_value_are_escaped() {
        let records = vec![record(&[("foo", "\""), ("bar", "A\"B\"\"C")])];
        let mut result = String::new();
        write_csv(&fixture(), &records, &mut result);
        assert_eq!(
            format!("foo,bar{EOL}\"\"\"\",\"A\"\"B\"\"\"\"C\"{EOL}"),
            result
        );
    }

    #[test]
    fn empty_fields() {
        let records = vec![
            record(&[("foo", ""), ("bar", "alpha")]),
            record(&[("foo", "beta"), ("bar", "")]),
            record(&[("foo", ""), ("bar", "")]),
        ];
        let mut result = String::new();
        write_csv(&fixture(), &records, &mut result);
        assert_eq!(format!("foo,bar{EOL},alpha{EOL}beta,{EOL},{EOL}"), result);
    }

    #[test]
    fn missing_values_are_treated_as_empty_values() {
        let records = vec![
            record(&[("bar", "alpha")]),
            record(&[("foo", "beta")]),
            record(&[]),
        ];
        let mut result = String::new();
        write_csv(&fixture(), &records, &mut result);
        assert_eq!(format!("foo,bar{EOL},alpha{EOL}beta,{EOL},{EOL}"), result);
    }
}
