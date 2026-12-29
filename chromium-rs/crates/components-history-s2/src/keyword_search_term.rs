// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/keyword_search_term.{h,cc}`.
//!
//! `sql::Statement` is `sql_s2::statement::Statement`. C++ befriends
//! `URLDatabase`, which fills the enumerators. Here the enumerators are created
//! by `new()` and the statement is set with `statement_mut()`, then
//! `mark_initialized()` is called with `is_valid()`, as `history_database.cc`
//! does.

use chromium_base::time::Time;
use components_history_s1::keyword_id::KeywordId;
use components_history_s1::url_row::UrlId;
use sql_s2::statement::Statement;

/// `history::KeywordSearchTermVisit`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeywordSearchTermVisit {
    /// The search term that was used.
    pub term: Vec<u16>,
    /// The search term, in lower case and with extra whitespace characters
    /// collapsed.
    pub normalized_term: Vec<u16>,
    /// The search term visit count.
    pub visit_count: i32,
    /// The time of the last visit.
    pub last_visit_time: Time,
    /// The optional calculated frecency score.
    pub score: Option<f64>,
}

/// `history::KeywordSearchTermRow`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeywordSearchTermRow {
    /// ID of the keyword.
    pub keyword_id: KeywordId,
    /// ID of the url.
    pub url_id: UrlId,
    /// The search term that was used.
    pub term: Vec<u16>,
    /// The search term, in lower case and with extra whitespace characters
    /// collapsed.
    pub normalized_term: Vec<u16>,
}

/// `history::KeywordSearchTermVisitList`.
pub type KeywordSearchTermVisitList = Vec<Box<KeywordSearchTermVisit>>;

/// `KeywordSearchTermVisitFromStatement()`.
fn keyword_search_term_visit_from_statement(statement: &mut Statement) -> KeywordSearchTermVisit {
    KeywordSearchTermVisit {
        term: statement.column_string16(0),
        normalized_term: statement.column_string16(1),
        visit_count: statement.column_int(2),
        last_visit_time: statement.column_time(3),
        score: None,
    }
}

/// `history::KeywordSearchTermVisitEnumerator`.
pub struct KeywordSearchTermVisitEnumerator {
    /// The statement that creates `KeywordSearchTermVisit`.
    statement: Statement,
    /// Whether `statement` can be executed.
    initialized: bool,
}

impl KeywordSearchTermVisitEnumerator {
    /// The enumerator before `URLDatabase` sets it up. It returns no visits.
    pub fn new() -> Self {
        Self {
            statement: Statement::new(),
            initialized: false,
        }
    }

    /// The statement, for `URLDatabase` to prepare.
    pub fn statement_mut(&mut self) -> &mut Statement {
        &mut self.statement
    }

    /// Sets whether the statement can be executed. C++ sets this to
    /// `statement_.is_valid()`.
    pub fn mark_initialized(&mut self, initialized: bool) {
        self.initialized = initialized;
    }

    /// `GetNextVisit()`: the next search term visit, or `None` when no visits
    /// are left.
    pub fn get_next_visit(&mut self) -> Option<Box<KeywordSearchTermVisit>> {
        if self.initialized && self.statement.step() {
            return Some(Box::new(keyword_search_term_visit_from_statement(
                &mut self.statement,
            )));
        }
        self.initialized = false;
        None
    }
}

impl Default for KeywordSearchTermVisitEnumerator {
    fn default() -> Self {
        Self::new()
    }
}

/// `history::KeywordSearchTermRowEnumerator`.
pub struct KeywordSearchTermRowEnumerator {
    /// The statement that creates `KeywordSearchTermRow`.
    statement: Statement,
}

impl KeywordSearchTermRowEnumerator {
    /// The enumerator before `URLDatabase` sets it up. It returns no rows.
    pub fn new() -> Self {
        Self {
            statement: Statement::new(),
        }
    }

    /// The statement, for `URLDatabase` to prepare.
    pub fn statement_mut(&mut self) -> &mut Statement {
        &mut self.statement
    }

    /// `GetNextRow()`: the next row, or `None` when no rows are left.
    pub fn get_next_row(&mut self) -> Option<Box<KeywordSearchTermRow>> {
        if !self.statement.step() {
            return None;
        }
        Some(Box::new(KeywordSearchTermRow {
            keyword_id: KeywordId::from_unsafe_value(self.statement.column_int64(0)),
            url_id: self.statement.column_int64(1),
            term: self.statement.column_string16(2),
            normalized_term: self.statement.column_string16(3),
        }))
    }
}

impl Default for KeywordSearchTermRowEnumerator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unprepared_visit_enumerator_returns_nothing() {
        let mut enumerator = KeywordSearchTermVisitEnumerator::new();
        assert!(enumerator.get_next_visit().is_none());
    }
}
