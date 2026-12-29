// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/visited_link_database.{h,cc}`.
//!
//! The C++ class is a base class with the pure virtual `GetDB()`. The Rust
//! trait [`VisitedLinkDatabase`] has the same functions as provided methods,
//! and `get_db` in their place.

use components_autofill_s13::url_converter::gurl_to_database_url;
use components_history_s1::url_row::UrlId;
use components_history_s2::history_types::{VisitedLinkId, VisitedLinkRow};
use sql_s1::statement_id::StatementId;
use sql_s2::database::{DatabaseHost, StatementRef};
use sql_s2::statement::Statement;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// The columns of a visited link row, as `HISTORY_VISITED_LINK_ROW_FIELDS`.
const HISTORY_VISITED_LINK_ROW_FIELDS: &str = "visited_links.id, visited_links.link_url_id, \
     visited_links.top_level_url, visited_links.frame_url, visited_links.visit_count";

/// The connection calls that the visited link functions need, beyond
/// [`DatabaseHost`]: the row id of the last insert and the number of rows that
/// the last change touched.
pub trait VisitedLinkDatabaseHost: DatabaseHost {
    /// `sql::Database::GetLastInsertRowId`.
    fn last_insert_row_id(&self) -> i64;

    /// `sql::Database::GetLastChangeCount`.
    fn last_change_count(&self) -> i32;
}

/// `VisitedLinkDatabase::VisitedLinkEnumerator`: enumerates the visited links
/// of a database, one by one.
pub struct VisitedLinkEnumerator {
    /// Whether [`VisitedLinkDatabase::init_visited_link_enumerator_for_everything`]
    /// has run.
    initialized: bool,
    statement: Statement,
}

impl VisitedLinkEnumerator {
    /// `VisitedLinkEnumerator::VisitedLinkEnumerator()`.
    pub fn new() -> Self {
        Self {
            initialized: false,
            statement: Statement::new(),
        }
    }

    /// `VisitedLinkEnumerator::GetNextVisitedLink`. Retrieves the next visited
    /// link. Returns false if no more visited links are available.
    pub fn get_next_visited_link<D: UrlFunctions>(
        &mut self,
        deps: &D,
        r: &mut VisitedLinkRow,
    ) -> bool {
        if self.statement.step() {
            fill_visited_link_row(deps, &mut self.statement, r);
            return true;
        }
        false
    }
}

impl Default for VisitedLinkEnumerator {
    fn default() -> Self {
        Self::new()
    }
}

/// `VisitedLinkDatabase::FillVisitedLinkRow`. Must be in sync with the fields
/// in `HISTORY_VISITED_LINK_ROW_FIELDS`.
pub fn fill_visited_link_row<D: UrlFunctions>(deps: &D, s: &mut Statement, i: &mut VisitedLinkRow) {
    i.id = s.column_int64(0);
    i.link_url_id = s.column_int64(1);
    i.top_level_url = GURL::from_bytes(deps, &s.column_string_view(2));
    i.frame_url = GURL::from_bytes(deps, &s.column_string_view(3));
    i.visit_count = s.column_int(4);
}

/// `VisitedLinkDatabase`: the visited link table. The implementor supplies the
/// connection with [`VisitedLinkDatabase::get_db`] and the URL functions that
/// the GURL conversions need.
pub trait VisitedLinkDatabase {
    /// The URL functions of the GURL conversions.
    type Deps: UrlFunctions;

    /// `VisitedLinkDatabase::GetDB`: the database for the functions in this
    /// interface.
    fn get_db(&self) -> &dyn VisitedLinkDatabaseHost;

    /// The URL functions that the conversions use.
    fn url_deps(&self) -> &Self::Deps;

    /// `VisitedLinkDatabase::DropVisitedLinkTable`. Deletes the visited link
    /// database. Returns true on success.
    fn drop_visited_link_table(&self) -> bool {
        self.get_db().execute("DROP TABLE visited_links")
    }

    /// `VisitedLinkDatabase::GetVisitedLinkRow`. Looks up a visited link given
    /// an id. Fills `info` with the data. Returns true on success.
    fn get_visited_link_row(
        &self,
        visited_link_id: VisitedLinkId,
        info: &mut VisitedLinkRow,
    ) -> bool {
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            &format!("SELECT {HISTORY_VISITED_LINK_ROW_FIELDS} FROM visited_links WHERE id=?"),
        ));
        statement.bind_int64(0, visited_link_id);
        if statement.step() {
            fill_visited_link_row(self.url_deps(), &mut statement, info);
            return true;
        }
        false
    }

    /// `VisitedLinkDatabase::GetRowForVisitedLink`. Looks up the given visited
    /// link partition key, and if it exists, fills `info` with the associated
    /// info and returns the ID of that visited link. Returns 0 if the visited
    /// link partition key was not found.
    fn get_row_for_visited_link(
        &self,
        link_url_id: UrlId,
        top_level_url: &GURL,
        frame_url: &GURL,
        info: &mut VisitedLinkRow,
    ) -> VisitedLinkId {
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            &format!(
                "SELECT {HISTORY_VISITED_LINK_ROW_FIELDS} FROM visited_links WHERE link_url_id=? \
                 AND top_level_url=? AND frame_url=?"
            ),
        ));
        statement.bind_int64(0, link_url_id);
        statement.bind_string(1, &gurl_to_database_url(self.url_deps(), top_level_url));
        statement.bind_string(2, &gurl_to_database_url(self.url_deps(), frame_url));
        if !statement.step() {
            return 0; // no data
        }
        fill_visited_link_row(self.url_deps(), &mut statement, info);
        info.id
    }

    /// `VisitedLinkDatabase::UpdateVisitedLinkRowVisitCount`. Given an
    /// already-existing row, updates that visited link's visit count. This can
    /// not change the link url id, top-level url, or frame url. Returns true on
    /// success.
    fn update_visited_link_row_visit_count(
        &self,
        visited_link_id: VisitedLinkId,
        visit_count: i32,
    ) -> bool {
        let db = self.get_db();
        let mut statement = Statement::from_ref(db.get_cached_statement(
            StatementId::new(file!(), line!()),
            "UPDATE visited_links SET visit_count=? WHERE id=?",
        ));
        statement.bind_int(0, visit_count);
        statement.bind_int64(1, visited_link_id);
        statement.run() && db.last_change_count() > 0
    }

    /// `VisitedLinkDatabase::AddVisitedLink`. Adds a row with the given
    /// information and returns the newly generated ID for the row. Returns 0 on
    /// error.
    fn add_visited_link(
        &self,
        link_url_id: UrlId,
        top_level_url: &GURL,
        frame_url: &GURL,
        visit_count: i32,
    ) -> VisitedLinkId {
        let db = self.get_db();
        let mut statement = Statement::from_ref(db.get_cached_statement(
            StatementId::new(file!(), line!()),
            "INSERT INTO visited_links (link_url_id, top_level_url, frame_url, visit_count) \
             VALUES (?,?,?,?)",
        ));
        statement.bind_int64(0, link_url_id);
        statement.bind_string(1, &gurl_to_database_url(self.url_deps(), top_level_url));
        statement.bind_string(2, &gurl_to_database_url(self.url_deps(), frame_url));
        statement.bind_int(3, visit_count);
        if !statement.run() {
            // The C++ logs VLOG(0) here. Logging is not ported.
            return 0;
        }
        db.last_insert_row_id()
    }

    /// `VisitedLinkDatabase::DeleteVisitedLinkRow`. Deletes the row of the
    /// corresponding visited link. Returns true if the statement ran.
    fn delete_visited_link_row(&self, id: VisitedLinkId) -> bool {
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "DELETE FROM visited_links WHERE id = ?",
        ));
        statement.bind_int64(0, id);
        statement.run()
    }

    /// `VisitedLinkDatabase::InitVisitedLinkEnumeratorForEverything`.
    /// Initializes `enumerator` to enumerate all visited links in the database.
    fn init_visited_link_enumerator_for_everything(
        &self,
        enumerator: &mut VisitedLinkEnumerator,
    ) -> bool {
        debug_assert!(!enumerator.initialized);
        let statement_ref: StatementRef = self.get_db().get_unique_statement(&format!(
            "SELECT {HISTORY_VISITED_LINK_ROW_FIELDS} FROM visited_links"
        ));
        enumerator.statement.assign(statement_ref);
        enumerator.initialized = enumerator.statement.is_valid();
        enumerator.initialized
    }

    /// `VisitedLinkDatabase::CreateVisitedLinkTable`. Creates the visited link
    /// table and its index, unless the table exists. Returns true on success.
    fn create_visited_link_table(&self) -> bool {
        let db = self.get_db();
        if db.does_table_exist("visited_links") {
            return true;
        }

        // Note: revise implementation for InsertOrUpdateVisitedLinkRowByID() if
        // you add any new constraints to the schema.
        let sql = "CREATE TABLE visited_links(\
                   id INTEGER PRIMARY KEY AUTOINCREMENT,\
                   link_url_id INTEGER NOT NULL,\
                   top_level_url LONGVARCHAR NOT NULL,\
                   frame_url LONGVARCHAR NOT NULL,\
                   visit_count INTEGER DEFAULT 0 NOT NULL)";
        if !db.execute(sql) {
            return false;
        }

        // Creates the index over visited_links so we can quickly look up based
        // on visited link.
        db.execute(
            "CREATE INDEX IF NOT EXISTS visited_links_index ON \
             visited_links (link_url_id, top_level_url, frame_url)",
        )
    }
}

#[cfg(test)]
#[path = "visited_link_database_tests.rs"]
mod tests;
