// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/import/csv_password.h`
//! and `.cc`: one credential read from a CSV file.

use url_s2::gurl::GURL;

/// `CSVPassword::Status`: the outcome of parsing one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The row was parsed.
    Ok = 0,
    /// The row or the header is not well formed CSV.
    SyntaxError = 1,
    /// The header is missing a column, or has a column twice.
    SemanticError = 2,
}

/// `CSVPassword`: a credential from one row of a CSV file.
///
/// The URL is either a valid [`GURL`], or the raw text of the URL field when
/// it is not a valid URL. An empty raw text is used when the field is missing.
#[derive(Debug, Clone, PartialEq)]
pub struct CsvPassword {
    url: Result<GURL, String>,
    username: String,
    password: String,
    note: String,
    status: Status,
}

impl CsvPassword {
    /// `CSVPassword(base::expected<GURL, std::string> url, ...)`.
    pub fn new(
        url: Result<GURL, String>,
        username: String,
        password: String,
        note: String,
        status: Status,
    ) -> Self {
        Self {
            url,
            username,
            password,
            note,
            status,
        }
    }

    /// `CSVPassword(GURL url, ...)`: a row whose URL is valid.
    pub fn with_url(
        url: GURL,
        username: String,
        password: String,
        note: String,
        status: Status,
    ) -> Self {
        Self::new(Ok(url), username, password, note, status)
    }

    /// `CSVPassword(std::string invalid_url, ...)`: a row whose URL is not a
    /// valid GURL. The raw text is kept.
    pub fn with_invalid_url(
        invalid_url: String,
        username: String,
        password: String,
        note: String,
        status: Status,
    ) -> Self {
        Self::new(Err(invalid_url), username, password, note, status)
    }

    /// `GetParseStatus()`.
    pub fn parse_status(&self) -> Status {
        self.status
    }

    /// `GetPassword()`.
    pub fn password(&self) -> &str {
        &self.password
    }

    /// `GetUsername()`.
    pub fn username(&self) -> &str {
        &self.username
    }

    /// `GetNote()`.
    pub fn note(&self) -> &str {
        &self.note
    }

    /// `GetURL()`: the URL, or the raw text of the URL field when the URL is
    /// not valid.
    pub fn url(&self) -> &Result<GURL, String> {
        &self.url
    }
}

impl Default for CsvPassword {
    /// `CSVPassword()`: no URL, no username, no password, no note, and a
    /// semantic error.
    fn default() -> Self {
        Self {
            url: Err(String::new()),
            username: String::new(),
            password: String::new(),
            note: String::new(),
            status: Status::SemanticError,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn default_is_semantic_error_with_empty_url() {
        let pwd = CsvPassword::default();
        assert_eq!(pwd.parse_status(), Status::SemanticError);
        assert_eq!(pwd.url(), &Err(String::new()));
        assert_eq!(pwd.username(), "");
        assert_eq!(pwd.password(), "");
        assert_eq!(pwd.note(), "");
    }

    #[test]
    fn constructors_keep_fields() {
        let valid = CsvPassword::with_url(
            gurl("https://a.com/"),
            "u".into(),
            "p".into(),
            "n".into(),
            Status::Ok,
        );
        assert_eq!(valid.url(), &Ok(gurl("https://a.com/")));
        assert_eq!(valid.username(), "u");
        assert_eq!(valid.password(), "p");
        assert_eq!(valid.note(), "n");
        assert_eq!(valid.parse_status(), Status::Ok);

        let invalid = CsvPassword::with_invalid_url(
            "not a url".into(),
            String::new(),
            String::new(),
            String::new(),
            Status::SyntaxError,
        );
        assert_eq!(invalid.url(), &Err("not a url".to_string()));
        assert_eq!(invalid.parse_status(), Status::SyntaxError);
    }

    #[test]
    fn status_values_match_cpp() {
        assert_eq!(Status::Ok as i32, 0);
        assert_eq!(Status::SyntaxError as i32, 1);
        assert_eq!(Status::SemanticError as i32, 2);
    }
}
