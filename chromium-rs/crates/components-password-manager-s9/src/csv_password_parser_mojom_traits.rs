// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/services/csv_password/public/mojom/csv_password_parser_mojom_traits.{h,cc}`.
//!
//! The C++ traits are the serializer of `password_manager::CSVPassword` in the
//! `CSVPassword` Mojo struct. The Rust mojom struct is a plain value, so the
//! traits are functions: the getters that the C++ `StructTraits` has, and
//! [`read`], which is `StructTraits::Read`.
//!
//! The URL is sent as its spec, as in `url/mojom/url_gurl_mojom_traits.cc`.

use chromium_mojom::components::password_manager::services::csv_password::public::mojom::csv_password_parser::{
    CSVPassword as MojomCsvPassword, CSVPassword_Status,
};
use chromium_mojom::url::mojom::url::Url as MojomUrl;
use components_password_manager_s2::browser::import::csv_password::{CsvPassword, Status};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// `url::kMaxURLChars` of `url/url_constants.h`: the longest URL that Mojo sends.
const K_MAX_URL_CHARS: usize = 2 * 1024 * 1024;

/// `EnumTraits<CSVPassword_Status, CSVPassword::Status>::ToMojom`.
pub fn status_to_mojom(status: Status) -> CSVPassword_Status {
    match status {
        Status::Ok => CSVPassword_Status::kOK,
        Status::SyntaxError => CSVPassword_Status::kSyntaxError,
        Status::SemanticError => CSVPassword_Status::kSemanticError,
    }
}

/// `EnumTraits<CSVPassword_Status, CSVPassword::Status>::FromMojom`.
pub fn status_from_mojom(status: CSVPassword_Status) -> Status {
    match status {
        CSVPassword_Status::kOK => Status::Ok,
        CSVPassword_Status::kSyntaxError => Status::SyntaxError,
        CSVPassword_Status::kSemanticError => Status::SemanticError,
    }
}

/// `StructTraits<CSVPasswordDataView, CSVPassword>::status`.
pub fn status(r: &CsvPassword) -> Status {
    r.parse_status()
}

/// `StructTraits<CSVPasswordDataView, CSVPassword>::url`: the URL, or the empty
/// URL when the URL is not valid (`GetURL().value_or(GURL())`).
pub fn url(r: &CsvPassword) -> MojomUrl {
    match r.url() {
        Ok(url) => gurl_to_mojom(url),
        Err(_) => MojomUrl { url: String::new() },
    }
}

/// `StructTraits<CSVPasswordDataView, CSVPassword>::invalid_url`: the raw text of
/// the URL field when the URL is not valid, and nothing when it is valid.
pub fn invalid_url(r: &CsvPassword) -> Option<String> {
    match r.url() {
        Ok(_) => None,
        Err(text) => Some(text.clone()),
    }
}

/// `StructTraits<CSVPasswordDataView, CSVPassword>::username`.
pub fn username(r: &CsvPassword) -> &str {
    r.username()
}

/// `StructTraits<CSVPasswordDataView, CSVPassword>::password`.
pub fn password(r: &CsvPassword) -> &str {
    r.password()
}

/// `StructTraits<CSVPasswordDataView, CSVPassword>::note`.
pub fn note(r: &CsvPassword) -> &str {
    r.note()
}

/// The whole `CSVPassword` struct of `r`, as the generated serializer sends it.
pub fn to_mojom(r: &CsvPassword) -> MojomCsvPassword {
    MojomCsvPassword {
        status: status_to_mojom(status(r)),
        url: url(r),
        username: username(r).to_owned(),
        password: password(r).to_owned(),
        note: note(r).to_owned(),
        invalid_url: invalid_url(r),
    }
}

/// `StructTraits<CSVPasswordDataView, CSVPassword>::Read`.
///
/// Returns `None` where the C++ `Read` returns false: when the URL is not a valid
/// URL and not empty. A valid URL is kept as a `GURL`. Otherwise the raw
/// `invalid_url` is kept, and a message without it is refused.
pub fn read(data: &MojomCsvPassword) -> Option<CsvPassword> {
    let status = status_from_mojom(data.status);
    let url = gurl_from_mojom(&data.url)?;
    let username = data.username.clone();
    let password = data.password.clone();
    let note = data.note.clone();
    if url.is_valid() {
        return Some(CsvPassword::with_url(url, username, password, note, status));
    }
    // The C++ `DCHECK(invalid_url.has_value())` is a check that is removed from
    // the release build, and the value is then read anyway. A message without an
    // invalid URL is refused here, so that no empty value is used.
    let invalid_url = data.invalid_url.clone()?;
    Some(CsvPassword::with_invalid_url(
        invalid_url,
        username,
        password,
        note,
        status,
    ))
}

/// `url::mojom::Url` of a GURL: the spec, or an empty string when the URL is
/// invalid or too long.
fn gurl_to_mojom(url: &GURL) -> MojomUrl {
    let spec = url.spec();
    let url_string = match std::str::from_utf8(spec) {
        Ok(text) if spec.len() <= K_MAX_URL_CHARS && url.is_valid() => text.to_owned(),
        _ => String::new(),
    };
    MojomUrl { url: url_string }
}

/// `StructTraits<url::mojom::UrlDataView, GURL>::Read`. An empty string is the
/// empty GURL. Any other string must be valid and no longer than
/// `K_MAX_URL_CHARS`, or the read fails.
fn gurl_from_mojom(url: &MojomUrl) -> Option<GURL> {
    if url.url.len() > K_MAX_URL_CHARS {
        return None;
    }
    let parsed = gurl(&url.url);
    if !url.url.is_empty() && (!parsed.is_valid() || parsed.spec().len() > K_MAX_URL_CHARS) {
        return None;
    }
    Some(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fake of `mojo::test::SerializeAndDeserialize`: the struct is converted
    /// to its Mojo form and read back.
    fn serialize_and_deserialize(input: &CsvPassword) -> Option<CsvPassword> {
        read(&to_mojom(input))
    }

    #[test]
    fn serialize_and_deserialize_malformed_url() {
        let input = CsvPassword::with_invalid_url(
            "ww1.google.com".to_owned(),
            "username".to_owned(),
            "password".to_owned(),
            "note".to_owned(),
            Status::Ok,
        );
        let output = serialize_and_deserialize(&input).expect("reads");
        assert_eq!(output.parse_status(), Status::Ok);
        assert_eq!(output, input);
    }

    #[test]
    fn serialize_and_deserialize_good_url() {
        let url = gurl("https://www.google.com");
        let input = CsvPassword::with_url(
            url,
            "username".to_owned(),
            "password".to_owned(),
            "note".to_owned(),
            Status::Ok,
        );
        let output = serialize_and_deserialize(&input).expect("reads");
        assert_eq!(output.parse_status(), Status::Ok);
        assert_eq!(output, input);
    }

    #[test]
    fn serialize_and_deserialize_syntax_error() {
        let input = CsvPassword::with_invalid_url(
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            Status::SyntaxError,
        );
        let output = serialize_and_deserialize(&input).expect("reads");
        assert_eq!(output, input);
    }

    #[test]
    fn serialize_and_deserialize_semantic_error() {
        let input = CsvPassword::with_invalid_url(
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            Status::SemanticError,
        );
        let output = serialize_and_deserialize(&input).expect("reads");
        assert_eq!(output, input);
    }

    #[test]
    fn read_refuses_invalid_url_without_raw_text() {
        let data = MojomCsvPassword {
            status: CSVPassword_Status::kOK,
            url: MojomUrl { url: String::new() },
            username: String::new(),
            password: String::new(),
            note: String::new(),
            invalid_url: None,
        };
        assert!(read(&data).is_none());
    }

    #[test]
    fn read_refuses_invalid_nonempty_url() {
        let data = MojomCsvPassword {
            status: CSVPassword_Status::kOK,
            url: MojomUrl {
                url: "ww1.google.com".to_owned(),
            },
            username: String::new(),
            password: String::new(),
            note: String::new(),
            invalid_url: Some("ww1.google.com".to_owned()),
        };
        assert!(read(&data).is_none());
    }
}
