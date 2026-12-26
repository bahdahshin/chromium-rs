// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/services/csv_password/csv_password_parser_impl.h`
//! and `.cc`: the Mojo service that parses CSV text into credentials.
//!
//! The conversion of one credential to `mojom::CSVPassword` is the getters of
//! the `StructTraits` in `public/mojom/csv_password_parser_mojom_traits.h`. It
//! is ported here as [`csv_password_to_mojom`], which is the only place the
//! parser uses it. The reading side of those traits is not ported.

use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::components::password_manager::services::csv_password::public::mojom::csv_password_parser::{
    CSVPassword as MojomCsvPassword, CSVPasswordParser, CSVPasswordSequence,
    CSVPassword_Status,
};
use chromium_mojom::url::mojom::url::Url;
use components_password_manager_s2::browser::import::csv_password::{CsvPassword, Status};
use components_password_manager_s2::browser::import::csv_password_sequence::CsvPasswordSequence as CsvRows;
use url_s2::gurl::GURL;

/// `CSVPasswordParserImpl`: answers `ParseCSV` calls on its receiver.
///
/// The receiver does not hold the parser itself, but a [`ParserTarget`] that
/// holds a `Weak` pointer to it. The parser owns the receiver, so a strong
/// pointer would form a reference cycle that is never freed. Dropping the
/// parser drops the receiver, which closes the pipe, as the C++ destructor does.
pub struct CsvPasswordParserImpl {
    /// `receiver_`: bound to the pending receiver in [`CsvPasswordParserImpl::new`].
    _receiver: Receiver<dyn CSVPasswordParser>,
}

impl CsvPasswordParserImpl {
    /// `CSVPasswordParserImpl(receiver)`: binds the parser to `receiver`.
    pub fn new(receiver: PendingReceiver<dyn CSVPasswordParser>) -> Rc<Self> {
        Rc::new_cyclic(|parser: &Weak<Self>| {
            let target: Rc<dyn CSVPasswordParser> = Rc::new(ParserTarget {
                parser: parser.clone(),
            });
            Self {
                _receiver: receiver.bind(target),
            }
        })
    }
}

/// The target of the receiver: forwards each call to the parser, which it
/// reaches only through a `Weak` pointer.
struct ParserTarget {
    parser: Weak<CsvPasswordParserImpl>,
}

impl CSVPasswordParser for ParserTarget {
    /// Forwards the call. If the parser is already gone, the callback is
    /// dropped without a reply, as Mojo does for a receiver that is closed.
    fn parse_csv(&self, raw_csv: String, callback: Box<dyn FnOnce(Option<CSVPasswordSequence>)>) {
        match self.parser.upgrade() {
            Some(parser) => parser.parse_csv(raw_csv, callback),
            None => drop(callback),
        }
    }
}

impl CSVPasswordParser for CsvPasswordParserImpl {
    /// `ParseCSV(raw_csv, callback)`: runs the callback with the parsed
    /// credentials, or with `None` when the header row is not usable. The
    /// callback runs before this method returns, as in the C++.
    fn parse_csv(&self, raw_csv: String, callback: Box<dyn FnOnce(Option<CSVPasswordSequence>)>) {
        let mut result: Option<CSVPasswordSequence> = None;
        if let Ok(mut rows) = CsvRows::create(&raw_csv) {
            let mut csv_passwords = Vec::new();
            while let Some(pwd) = rows.next_password() {
                csv_passwords.push(csv_password_to_mojom(&pwd));
            }
            result = Some(CSVPasswordSequence { csv_passwords });
        }
        callback(result);
    }
}

/// The `StructTraits<mojom::CSVPasswordDataView, CSVPassword>` of the C++:
/// `status`, `url`, `invalid_url`, `username`, `password` and `note`.
///
/// The `url` is the spec of the valid URL, or the empty spec when the URL is
/// not valid. `invalid_url` holds the raw text of the URL field in that case.
pub fn csv_password_to_mojom(pwd: &CsvPassword) -> MojomCsvPassword {
    let (url, invalid_url) = match pwd.url() {
        Ok(gurl) => (mojom_url_of(gurl), None),
        Err(raw) => (mojom_url_of(&GURL::default()), Some(raw.clone())),
    };
    MojomCsvPassword {
        status: status_to_mojom(pwd.parse_status()),
        url,
        invalid_url,
        username: pwd.username().to_string(),
        password: pwd.password().to_string(),
        note: pwd.note().to_string(),
    }
}

/// `EnumTraits<mojom::CSVPassword_Status, CSVPassword::Status>::ToMojom`.
fn status_to_mojom(status: Status) -> CSVPassword_Status {
    match status {
        Status::Ok => CSVPassword_Status::kOK,
        Status::SyntaxError => CSVPassword_Status::kSyntaxError,
        Status::SemanticError => CSVPassword_Status::kSemanticError,
    }
}

/// The `url.mojom.Url` that holds the spec of `url`. A Mojo string is UTF-8.
/// The spec of a canonical GURL is ASCII, so the conversion never loses data.
fn mojom_url_of(url: &GURL) -> Url {
    Url {
        url: String::from_utf8(url.spec().to_vec()).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;
    use std::cell::RefCell;
    use url_parse_s1::gurl;

    /// Creates a parser whose receiver is never called through a remote, as
    /// the C++ test does with an empty `PendingReceiver`.
    fn make_parser() -> Rc<CsvPasswordParserImpl> {
        let queue = TaskQueue::default();
        let (_remote, receiver) = pipe::<dyn CSVPasswordParser>(&queue);
        CsvPasswordParserImpl::new(receiver)
    }

    /// Parses `raw_csv` and returns the sequence the callback received.
    fn parse(raw_csv: &str) -> Option<CSVPasswordSequence> {
        let parser = make_parser();
        let replies: Rc<RefCell<Vec<Option<CSVPasswordSequence>>>> =
            Rc::new(RefCell::new(Vec::new()));
        let sink = replies.clone();
        parser.parse_csv(
            raw_csv.to_string(),
            Box::new(move |sequence| sink.borrow_mut().push(sequence)),
        );
        let mut replies = replies.borrow_mut();
        assert_eq!(replies.len(), 1);
        replies.pop().flatten()
    }

    /// The spec that a GURL made from `url` has, as the Mojo string.
    fn spec_of(url: &str) -> String {
        String::from_utf8_lossy(gurl(url).spec()).into_owned()
    }

    #[test]
    fn parser_is_freed_when_its_owner_drops_it() {
        let parser = make_parser();
        let weak = Rc::downgrade(&parser);
        assert!(weak.upgrade().is_some());
        drop(parser);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn parse_empty_file() {
        assert!(parse("").is_none());
    }

    #[test]
    fn parse_header_only_file() {
        let raw_csv = "Display Name,   ,Login,Secret Question,Password,URL,Timestamp";
        let sequence = parse(raw_csv);
        assert!(sequence.is_some());
        assert!(sequence.is_some_and(|s| s.csv_passwords.is_empty()));
    }

    #[test]
    fn parse_header_only_file_only_basics() {
        let sequence = parse("Login,Password,URL");
        assert!(sequence.is_some_and(|s| s.csv_passwords.is_empty()));
    }

    #[test]
    fn parse_good_file() {
        let raw_csv = concat!(
            "Display Name,   ,Login,Secret Question,Password,URL,Timestamp\n",
            "        DN           , v ,user,?               ,pwd,http://example.com,123\n",
            "                     , < ,Alice,123?           ,even,https://example.net,213,pas\n",
            "        :)           ,   ,Bob,ABCD!            ,odd,https://example.org,132",
        );
        let sequence = parse(raw_csv);
        let passwords = sequence.map(|s| s.csv_passwords).unwrap_or_default();
        assert_eq!(passwords.len(), 3);

        assert_eq!(passwords[0].url.url, spec_of("http://example.com"));
        assert_eq!(passwords[0].username, "user");
        assert_eq!(passwords[0].password, "pwd");

        assert_eq!(passwords[1].url.url, spec_of("https://example.net"));
        assert_eq!(passwords[1].username, "Alice");
        assert_eq!(passwords[1].password, "even");

        assert_eq!(passwords[2].url.url, spec_of("https://example.org"));
        assert_eq!(passwords[2].username, "Bob");
        assert_eq!(passwords[2].password, "odd");
    }

    #[test]
    fn parse_file_missing_password() {
        let raw_csv = concat!(
            "Display Name,   ,Login,Secret Question,Password,URL,Timestamp\n",
            "        :)           ,   ,Bob,ABCD!            ,,https://example.org,132",
        );
        let passwords = parse(raw_csv).map(|s| s.csv_passwords).unwrap_or_default();
        assert_eq!(passwords.len(), 1);
        assert_eq!(passwords[0].username, "Bob");
        assert_eq!(passwords[0].url.url, spec_of("https://example.org"));
    }

    #[test]
    fn parse_file_missing_fields() {
        let raw_csv = concat!(
            "Display Name,   ,Login,Secret Question,Password,URL,Timestamp\n",
            "        :)        Bob,ABCD!,blabla,https://example.org,132",
        );
        let passwords = parse(raw_csv).map(|s| s.csv_passwords).unwrap_or_default();
        assert_eq!(passwords.len(), 1);
        assert_eq!(passwords[0].username, "blabla");
        assert_eq!(passwords[0].password, "132");
        // `GetURL()` is an error with the empty raw text.
        assert_eq!(passwords[0].invalid_url.as_deref(), Some(""));
        assert_eq!(passwords[0].url.url, "");
    }

    #[test]
    fn skips_empty_lines() {
        let csv = concat!(
            "Display Name,Login,Secret Question,Password,URL,Timestamp\n",
            "\n",
            "\t\t\t\r\n",
            "            \n",
            "non_empty,pwd\n",
            "non_empty,pwd\n",
            "    ",
        );
        let passwords = parse(csv).map(|s| s.csv_passwords).unwrap_or_default();
        assert_eq!(passwords.len(), 2);
        assert_eq!(passwords[0].username, "pwd");
        assert_eq!(passwords[1].username, "pwd");
    }

    #[test]
    fn iteration() {
        let csv = concat!(
            "Display Name,,Login,Secret Question,Password,URL,Timestamp,Note\n",
            "DN,value-of-an-empty-named-column,user,?,pwd,http://example.com,123,\"Note\nwith two lines\"\n",
            ",<,Alice,123?,even,https://example.net,213,,past header count = ignored\n",
            ":),,Bob,ABCD!,odd,https://example.org,132,regular note\n",
        );
        // (url, username, password, note), as in the C++ test.
        let expected = [
            ("http://example.com", "user", "pwd", "Note\nwith two lines"),
            ("https://example.net", "Alice", "even", ""),
            ("https://example.org", "Bob", "odd", "regular note"),
        ];
        let passwords = parse(csv).map(|s| s.csv_passwords).unwrap_or_default();
        assert_eq!(passwords.len(), 3);
        for (pwd, (url, username, password, note)) in passwords.iter().zip(expected) {
            assert_eq!(pwd.url.url, spec_of(url));
            assert_eq!(pwd.username, username);
            assert_eq!(pwd.password, password);
            assert_eq!(pwd.note, note);
        }
    }

    #[test]
    fn missing_eol_at_eof() {
        let csv = "url,login,password\nhttp://a.com,l,p";
        let passwords = parse(csv).map(|s| s.csv_passwords).unwrap_or_default();
        assert_eq!(passwords.len(), 1);
        assert_eq!(passwords[0].url.url, spec_of("http://a.com"));
        assert_eq!(passwords[0].username, "l");
        assert_eq!(passwords[0].password, "p");
    }

    #[test]
    fn accepts_different_note_column_names() {
        for note_column_name in ["note", "notes", "comment", "comments"] {
            let csv = format!("url,login,password,{note_column_name}\nhttp://a.com,l,p,n");
            let passwords = parse(&csv).map(|s| s.csv_passwords).unwrap_or_default();
            assert_eq!(passwords.len(), 1);
            assert_eq!(passwords[0].note, "n");
        }
    }

    #[test]
    fn contains_multiple_acceptable_note_columns() {
        // Note column names priority: note > notes > comment > comments.
        let csv = "url,login,password,comment,note,notes\nhttp://a.com,l,p,note a,note b,note c";
        let passwords = parse(csv).map(|s| s.csv_passwords).unwrap_or_default();
        assert_eq!(passwords.len(), 1);
        assert_eq!(passwords[0].note, "note b");
    }

    #[test]
    fn non_ascii_characters() {
        let csv = "username,password,note,origin\n\x07\t\x0B\x1F,$\u{a2}\u{2603}\u{24b62},\"A\"\n";
        let passwords = parse(csv).map(|s| s.csv_passwords).unwrap_or_default();
        assert_eq!(passwords.len(), 1);
        assert_eq!(passwords[0].username, "\x07\t\x0B\x1F");
        assert_eq!(passwords[0].password, "$\u{a2}\u{2603}\u{24b62}");
        assert_eq!(passwords[0].note, "A");
    }

    #[test]
    fn escaped_characters() {
        let csv = "username, password, note, origin\n\"A\rB\",\"B\nC\",\"C\r\nD\",\"D\n";
        let passwords = parse(csv).map(|s| s.csv_passwords).unwrap_or_default();
        assert_eq!(passwords.len(), 1);
        assert_eq!(passwords[0].username, "A\rB");
        assert_eq!(passwords[0].password, "B\nC");
        assert_eq!(passwords[0].note, "C\r\nD");
    }
}
