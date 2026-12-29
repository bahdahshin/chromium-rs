// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/import/csv_password_sequence.h`
//! and `.cc`: reads the credentials of a CSV file, one row at a time.

use super::csv_field_parser::CsvFieldParser;
use super::csv_password::{CsvPassword, Status};
use chromium_base::strings::trim_ascii_whitespace;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// The column of each label, as the header row of the file gives them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ColumnMap {
    origin: usize,
    username: usize,
    password: usize,
    note: Option<usize>,
}

/// Which required column a header name stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    Origin,
    Username,
    Password,
}

/// The lower-case header names that stand for each label.
fn name_to_label(name: &str) -> Option<Label> {
    match name {
        "url" | "website" | "origin" | "hostname" | "login_uri" => Some(Label::Origin),
        "username" | "user" | "login" | "account" | "login_username" => Some(Label::Username),
        "password" | "login_password" => Some(Label::Password),
        _ => None,
    }
}

/// The priority of each note column name. A lower number wins.
fn note_header_priority(name: &str) -> Option<usize> {
    match name {
        "note" => Some(0),
        "notes" => Some(1),
        "comment" => Some(2),
        "comments" => Some(3),
        _ => None,
    }
}

/// `UnescapeCSVField`: replaces each `""` with `"`.
fn unescape_csv_field(text: &str) -> String {
    text.replace("\"\"", "\"")
}

/// `ConsumeCSVLine`: removes one line from the front of `input` and returns
/// it without its line break. A line break inside quotation marks does not end
/// the line. A carriage return just before the line feed is removed as well.
fn consume_csv_line<'a>(input: &mut &'a str) -> &'a str {
    let text: &'a str = input;
    let mut inside_quotes = false;
    let mut last_char_was_cr = false;
    for (current, c) in text.bytes().enumerate() {
        match c {
            b'\n' if !inside_quotes => {
                let eol_start = if last_char_was_cr {
                    current.saturating_sub(1)
                } else {
                    current
                };
                let line = text.get(..eol_start).unwrap_or_default();
                *input = text.get(current + 1..).unwrap_or_default();
                return line;
            }
            b'"' => inside_quotes = !inside_quotes,
            _ => {}
        }
        last_char_was_cr = c == b'\r';
    }
    // The whole input is one line.
    std::mem::take(input)
}

/// `CSVPasswordSequence`: the credential rows of a CSV file, after the header
/// row that says which column holds which field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvPasswordSequence<'a> {
    /// The meaning of particular columns in the rows.
    column_map: ColumnMap,
    /// The rows that have not been read yet.
    remaining_rows: &'a str,
}

impl<'a> CsvPasswordSequence<'a> {
    /// `CSVPasswordSequence::Create(std::string_view csv)`: reads the header
    /// row. Returns the header's parse status when it is not usable.
    pub fn create(csv: &'a str) -> Result<Self, Status> {
        // LINT.IfChange(HeaderParsing)
        if csv.is_empty() {
            return Err(Status::SyntaxError);
        }
        let mut remaining = csv;
        let header_row = consume_csv_line(&mut remaining);

        let mut origin: Option<usize> = None;
        let mut username: Option<usize> = None;
        let mut password: Option<usize> = None;
        let mut note: Option<usize> = None;
        let mut note_column_priority = usize::MAX;
        let mut has_duplicate_label = false;

        let mut parser = CsvFieldParser::new(header_row);
        let mut col_index = 0usize;
        while let Some(raw_name) = parser.next_field() {
            let raw_name = match raw_name {
                Ok(name) => name,
                Err(_) => return Err(Status::SyntaxError),
            };
            let name = trim_ascii_whitespace(raw_name).to_ascii_lowercase();
            if let Some(label) = name_to_label(&name) {
                let slot = match label {
                    Label::Origin => &mut origin,
                    Label::Username => &mut username,
                    Label::Password => &mut password,
                };
                if slot.replace(col_index).is_some() {
                    has_duplicate_label = true;
                }
            } else if let Some(priority) = note_header_priority(&name) {
                if note_column_priority > priority {
                    // If there are multiple columns matching one of the
                    // accepted "note" field names, the one with the lowest
                    // priority is used.
                    note = Some(col_index);
                    note_column_priority = priority;
                }
            }
            col_index += 1;
        }

        // Check that each of the required labels is uniquely assigned to a
        // column.
        let (Some(origin), Some(username), Some(password)) = (origin, username, password) else {
            return Err(Status::SemanticError);
        };
        if has_duplicate_label {
            return Err(Status::SemanticError);
        }
        // LINT.ThenChange(//components/password_manager/core/browser/import/rust/header_parser.rs:HeaderParsing)

        Ok(Self {
            column_map: ColumnMap {
                origin,
                username,
                password,
                note,
            },
            remaining_rows: remaining,
        })
    }

    /// `NextPassword()`: parses and returns the next non-empty credential row,
    /// or `None` at the end of the data.
    pub fn next_password(&mut self) -> Option<CsvPassword> {
        while !self.remaining_rows.is_empty() {
            // LINT.IfChange(SkipEmptyRows)
            let line = consume_csv_line(&mut self.remaining_rows);
            let row = line.trim_start_matches(['\r', ' ', '\t']);
            if row.is_empty() {
                continue;
            }
            // LINT.ThenChange(//components/password_manager/core/browser/import/rust/lib.rs:SkipEmptyRows)

            // LINT.IfChange(RowParsing)
            let mut url: Result<GURL, String> = Err(String::new());
            let mut username = String::new();
            let mut password = String::new();
            let mut note = String::new();
            let mut status = Status::Ok;

            let mut parser = CsvFieldParser::new(row);
            let mut field_idx = 0usize;
            while let Some(field) = parser.next_field() {
                let field = match field {
                    Ok(field) => field,
                    Err(_) => {
                        status = Status::SyntaxError;
                        break;
                    }
                };
                if field_idx == self.column_map.origin {
                    let gurl_value = gurl(field);
                    url = if gurl_value.is_valid() {
                        Ok(gurl_value)
                    } else {
                        Err(unescape_csv_field(field))
                    };
                } else if field_idx == self.column_map.username {
                    username = unescape_csv_field(field);
                } else if field_idx == self.column_map.password {
                    password = unescape_csv_field(field);
                } else if self.column_map.note == Some(field_idx) {
                    note = unescape_csv_field(field);
                }
                field_idx += 1;
            }
            // LINT.ThenChange(//components/password_manager/core/browser/import/rust/row_parser.rs:RowParsing)

            return Some(CsvPassword::new(url, username, password, note, status));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    fn sequence(csv: &str) -> CsvPasswordSequence<'_> {
        match CsvPasswordSequence::create(csv) {
            Ok(seq) => seq,
            Err(status) => panic!("unexpected header status {status:?}"),
        }
    }

    #[test]
    fn skips_empty_lines() {
        let csv = "Display Name,Login,Secret Question,Password,URL,Timestamp\n\
                   \n\
                   \t\t\t\r\n\
                   \x20           \n\
                   non_empty,pwd\n\
                   non_empty,pwd\n\
                   \x20   ";
        let mut seq = sequence(csv);
        assert!(seq.next_password().is_some());
        assert!(seq.next_password().is_some());
        assert_eq!(seq.next_password(), None);
    }

    #[test]
    fn all_rows_are_empty() {
        let csv = "url,username,password\n     \t   \r\n \n\n         ";
        let mut seq = sequence(csv);
        assert_eq!(seq.next_password(), None);
    }

    #[test]
    fn iteration() {
        let csv = "Display Name,,Login,Secret Question,Password,URL,Timestamp,Note\n\
                   DN,value-of-an-empty-named-column,user,?,pwd,http://example.com,123,\"Note\nwith two lines\"\n\
                   ,<,Alice,123?,even,https://example.net,213,,past header count = ignored\n\
                   :),,Bob,ABCD!,odd,https://example.org,132,regular note\n";
        let expected = [
            ("http://example.com", "user", "pwd", "Note\nwith two lines"),
            ("https://example.net", "Alice", "even", ""),
            ("https://example.org", "Bob", "odd", "regular note"),
        ];
        let mut seq = sequence(csv);
        for (url, username, password, note) in expected {
            let pwd = seq.next_password();
            let Some(pwd) = pwd else {
                panic!("expected a credential for {url}");
            };
            assert_eq!(pwd.url(), &Ok(gurl(url)));
            assert_eq!(pwd.username(), username);
            assert_eq!(pwd.password(), password);
            assert_eq!(pwd.note(), note);
        }
        assert_eq!(seq.next_password(), None);
    }

    #[test]
    fn missing_eol_at_eof() {
        let csv = "url,login,password\nhttp://a.com,l,p";
        let mut seq = sequence(csv);
        let Some(pwd) = seq.next_password() else {
            panic!("expected a credential");
        };
        assert_eq!(pwd.url(), &Ok(gurl("http://a.com")));
        assert_eq!(pwd.username(), "l");
        assert_eq!(pwd.password(), "p");
        assert_eq!(seq.next_password(), None);
    }

    #[test]
    fn accepts_different_note_column_names() {
        for note_column_name in ["note", "notes", "comment", "comments"] {
            let csv = format!("url,login,password,{note_column_name}\nhttp://a.com,l,p,n");
            let mut seq = sequence(&csv);
            let Some(pwd) = seq.next_password() else {
                panic!("expected a credential for {note_column_name}");
            };
            assert_eq!(pwd.note(), "n");
            assert_eq!(seq.next_password(), None);
        }
    }

    #[test]
    fn contains_multiple_acceptable_note_columns() {
        // note > notes > comment > comments
        let csv = "url,login,password,comment,note,notes\nhttp://a.com,l,p,note a,note b,note c";
        let mut seq = sequence(csv);
        let Some(pwd) = seq.next_password() else {
            panic!("expected a credential");
        };
        assert_eq!(pwd.note(), "note b");
        assert_eq!(seq.next_password(), None);
    }

    #[test]
    fn header_parsed_with_status() {
        let cases: [(&str, &str, Status); 12] = [
            ("Default", "url,username,password", Status::Ok),
            ("Uppercase", "URL,USERNAME,PASSWORD", Status::Ok),
            ("Quoted", "\"url\",\"username\",\"password\"", Status::Ok),
            ("Variation #1", "website,user,password", Status::Ok),
            ("Variation #2", "origin,login,password", Status::Ok),
            ("Variation #3", "hostname,account,password", Status::Ok),
            (
                "Variation #4",
                "login_uri,login_username,login_password",
                Status::Ok,
            ),
            (
                "Allow spaces in header",
                " Display Name ,  Login,Secret Question ,  Password,  URL,  Timestamp   ",
                Status::Ok,
            ),
            // Leave out URL but use both "UserName" and "Login". That way the
            // username column is duplicated while the overall number of
            // interesting columns matches the number of labels.
            (
                "Duplicated columns",
                "UserName,Login,Secret Question,Password,Timestamp\n",
                Status::SemanticError,
            ),
            (
                "Missing columns",
                ":),Bob,ABCD!,odd,https://example.org,132\n",
                Status::SemanticError,
            ),
            ("Empty", "", Status::SyntaxError),
            (
                "Unmatched quote",
                "Display Name,Login,Secret Question,Password,URL,Timestamp,\"\n",
                Status::SyntaxError,
            ),
        ];
        for (name, csv, status) in cases {
            match CsvPasswordSequence::create(csv) {
                Ok(mut seq) => {
                    assert_eq!(status, Status::Ok, "{name}");
                    assert_eq!(seq.next_password(), None, "{name}");
                }
                Err(actual) => assert_eq!(actual, status, "{name}"),
            }
        }
    }

    #[test]
    fn row_success() {
        struct RowTestCase {
            name: &'static str,
            csv: &'static str,
            origin: &'static str,
            username: &'static str,
            password: &'static str,
            note: &'static str,
        }
        let cases = [
            RowTestCase {
                name: "all columns specified",
                csv: "url,username,password,note\nhttp://example.com,user,password,secret note",
                origin: "http://example.com",
                username: "user",
                password: "password",
                note: "secret note",
            },
            RowTestCase {
                name: "empty username",
                csv: "url,password,username\nhttp://example.com,password,",
                origin: "http://example.com",
                username: "",
                password: "password",
                note: "",
            },
            RowTestCase {
                name: "permuted and inserted columns",
                csv: "a,username,url,b,password\nX,the-user,https://example.org,Y,pwd",
                origin: "https://example.org",
                username: "the-user",
                password: "pwd",
                note: "",
            },
            RowTestCase {
                name: "Android",
                csv: "password,username,url\npwd,the-user,android://host@example,Y,X",
                origin: "android://host@example",
                username: "the-user",
                password: "pwd",
                note: "",
            },
            RowTestCase {
                name: "Escaped quotes",
                csv: "url,username,password\nhttp://example.org,\"\",\"\"\"\"\"\"",
                origin: "http://example.org",
                username: "",
                password: "\"\"",
                note: "",
            },
            RowTestCase {
                name: "Escaped quotes 2",
                csv: "url,username,password\nhttp://example.org,\"\"\"\",\"A\"\"B\"\"\"\"C\"",
                origin: "http://example.org",
                username: "\"",
                password: "A\"B\"\"C",
                note: "",
            },
            RowTestCase {
                name: "Escaped commas and quotes",
                csv: "url,a,username,password\nhttp://example.org,\"a\"\"b\",\"u,+,c\",\"p\"\"\"",
                origin: "http://example.org",
                username: "u,+,c",
                password: "p\"",
                note: "",
            },
            RowTestCase {
                name: "Escaped line breaks",
                csv: "url,password,username\nhttp://example.org,\"a\nb\",\"u\r\nse\rr\"",
                origin: "http://example.org",
                username: "u\r\nse\rr",
                password: "a\nb",
                note: "",
            },
            RowTestCase {
                name: "Extra spaces preserved",
                csv: "url,username,password\nhttp://example.org, user ,  pwd  ",
                origin: "http://example.org",
                username: " user ",
                password: "  pwd  ",
                note: "",
            },
            RowTestCase {
                name: "Enclosing quotes are trimmed",
                csv: "url,username,password\nhttp://example.org,\"user\",\"pwd\"",
                origin: "http://example.org",
                username: "user",
                password: "pwd",
                note: "",
            },
            RowTestCase {
                name: "Chars outside ASCII printable preserved verbatim",
                csv: "url,username,password\nhttp://example.org,\x07\t\x0B\x1F,$\u{a2}\u{2603}\u{24b62}",
                origin: "http://example.org",
                username: "\x07\t\x0B\x1F",
                password: "$\u{a2}\u{2603}\u{24b62}",
                note: "",
            },
            RowTestCase {
                name: "path preserved",
                csv: "password,username,url\npassword,user,http://example.com/path",
                origin: "http://example.com/path",
                username: "user",
                password: "password",
                note: "",
            },
        ];
        for case in cases {
            let mut seq = sequence(case.csv);
            let Some(pwd) = seq.next_password() else {
                panic!("{}: expected a credential", case.name);
            };
            assert_eq!(pwd.parse_status(), Status::Ok, "{}", case.name);
            assert_eq!(pwd.url(), &Ok(gurl(case.origin)), "{}", case.name);
            assert_eq!(pwd.username(), case.username, "{}", case.name);
            assert_eq!(pwd.password(), case.password, "{}", case.name);
            assert_eq!(pwd.note(), case.note, "{}", case.name);
            assert_eq!(seq.next_password(), None, "{}", case.name);
        }
    }

    #[test]
    fn row_syntax_error() {
        for malformed_row in ["\"", "Url,Username,\"Password\n"] {
            let csv = format!("url,username,password\n{malformed_row}");
            let mut seq = sequence(&csv);
            let Some(pwd) = seq.next_password() else {
                panic!("expected a credential for {malformed_row:?}");
            };
            assert_eq!(pwd.parse_status(), Status::SyntaxError);
        }
    }
}
