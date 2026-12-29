// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/url_database.{h,cc}`.
//!
//! `URLDatabase` is a C++ class with a pure virtual `GetDB()`. Here it is the
//! trait [`UrlDatabase`]: the implementor supplies the connection with
//! [`UrlDatabase::get_db`], the URL functions that the GURL conversions need,
//! and the few services the class calls. Every member function of the C++
//! class is a default method of the trait, with the same behaviour.
//!
//! The calls that `sql::Database` makes beyond [`DatabaseHost`] are in
//! [`UrlDatabaseHost`]. The keyword search term enumerators are the types of
//! `components-history-s2`, and `NormalizeTerm` and `CollapseWhitespace` are
//! the functions of `components-leveldb-proto-s2`.

use std::cell::Cell;
use std::collections::BTreeMap;

use chromium_base::time::{Clock, Time, TimeDelta};
use components_autofill_s13::upper_bound_string::upper_bound_string;
use components_autofill_s13::url_converter::gurl_to_database_url;
use components_crash_s1::crash_key::CrashKeyString;
use components_history_s1::keyword_id::KeywordId;
use components_history_s1::url_row::{URLRow, URLRows, UrlId};
use components_history_s2::keyword_search_term::{
    KeywordSearchTermRow, KeywordSearchTermRowEnumerator, KeywordSearchTermVisitEnumerator,
};
use components_leveldb_proto_s2::keyword_search_term_util::{collapse_whitespace, normalize_term};
use query_parser::{
    does_query_match_words, extract_query_words, parse_query_nodes, MatchingAlgorithm,
};
use sql_s1::statement_id::StatementId;
use sql_s2::database::DatabaseHost;
use sql_s2::statement::Statement;
use third_party_api::icu::TextServices;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// `HISTORY_URL_ROW_FIELDS`: the columns that [`fill_url_row`] reads, in order.
const HISTORY_URL_ROW_FIELDS: &str = " urls.id, urls.url, urls.title, urls.visit_count, \
     urls.typed_count, urls.last_visit_time, urls.hidden ";

/// `URLDatabase::kNumURLRowFields`.
pub const NUM_URL_ROW_FIELDS: i32 = 9;

/// `kLowQualityMatchTypedLimit`.
pub const LOW_QUALITY_MATCH_TYPED_LIMIT: i32 = 1;

/// `kLowQualityMatchVisitLimit`.
pub const LOW_QUALITY_MATCH_VISIT_LIMIT: i32 = 4;

/// `kLowQualityMatchAgeLimitInDays`.
pub const LOW_QUALITY_MATCH_AGE_LIMIT_IN_DAYS: i64 = 3;

/// `history::URLCountAndLastVisitRow`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct URLCountAndLastVisitRow {
    /// The number of URLs.
    pub count: i32,
    /// The time of the last visit.
    pub last_visit_time: Time,
}

/// The `sql::Database` calls that the URL table functions need, beyond
/// [`DatabaseHost`].
pub trait UrlDatabaseHost: DatabaseHost {
    /// `sql::Database::GetLastInsertRowId`.
    fn last_insert_row_id(&self) -> i64;

    /// `sql::Database::GetLastChangeCount`.
    fn last_change_count(&self) -> i64;

    /// `sql::Database::DoesColumnExist`.
    fn does_column_exist(&self, table_name: &str, column_name: &str) -> bool;

    /// `sql::Database::GetErrorMessage`: the message of the last error, or
    /// `None` when there is none.
    fn get_error_message(&self) -> Option<String>;
}

/// `recreate_url_table_description`: the error of the copy in
/// `RecreateURLTableWithAllContents`, kept for crash reports.
pub static RECREATE_URL_TABLE_DESCRIPTION: CrashKeyString<256> =
    CrashKeyString::new("recreate_url_table_description");

/// The state of a [`UrlDatabase`] that the C++ class keeps in its members.
#[derive(Debug, Default)]
pub struct UrlDatabaseState {
    /// `has_keyword_search_terms_`: true if
    /// [`UrlDatabase::init_keyword_search_terms_table`] has been invoked. Not
    /// all subclasses have keyword search terms.
    has_keyword_search_terms: Cell<bool>,
}

impl UrlDatabaseState {
    /// `URLDatabase::URLDatabase()`.
    pub fn new() -> Self {
        Self {
            has_keyword_search_terms: Cell::new(false),
        }
    }
}

/// `URLDatabase::URLEnumeratorBase`: the statement of an enumerator.
pub struct URLEnumeratorBase {
    /// `initialized_`.
    initialized: bool,
    /// `statement_`.
    statement: Statement,
}

impl URLEnumeratorBase {
    /// `URLDatabase::URLEnumeratorBase::URLEnumeratorBase()`.
    pub fn new() -> Self {
        Self {
            initialized: false,
            statement: Statement::new(),
        }
    }
}

impl Default for URLEnumeratorBase {
    fn default() -> Self {
        Self::new()
    }
}

/// `URLDatabase::URLEnumerator`: enumerates the URLs of a database.
pub struct URLEnumerator {
    base: URLEnumeratorBase,
}

impl URLEnumerator {
    /// `URLDatabase::URLEnumerator::URLEnumerator()`.
    pub fn new() -> Self {
        Self {
            base: URLEnumeratorBase::new(),
        }
    }

    /// `URLDatabase::URLEnumerator::GetNextURL`. Retrieves the next URL.
    /// Returns false if no more URLs are available.
    pub fn get_next_url<D: UrlFunctions>(&mut self, deps: &D, r: &mut URLRow) -> bool {
        while self.base.statement.step() {
            if fill_url_row(deps, &mut self.base.statement, r) {
                // `CHECK(r->url().is_valid())`: `fill_url_row` returns true only
                // for a valid URL.
                assert!(r.url().is_valid());
                return true;
            }
        }
        false
    }
}

impl Default for URLEnumerator {
    fn default() -> Self {
        Self::new()
    }
}

/// `URLDatabase::FillURLRow`. Fills `i` from the current row of `s`. Returns
/// false, and leaves `i` unchanged, if the URL of the row is not valid.
pub fn fill_url_row<D: UrlFunctions>(deps: &D, s: &mut Statement, i: &mut URLRow) -> bool {
    let url = GURL::from_bytes(deps, &s.column_string_view(1));
    if !url.is_valid() {
        return false;
    }
    i.set_id(s.column_int64(0));
    i.set_url(url);
    i.set_title(&s.column_string16(2));
    i.set_visit_count(s.column_int(3));
    i.set_typed_count(s.column_int(4));
    i.set_last_visit(s.column_time(5));
    i.set_hidden(s.column_int(6) != 0);
    true
}

/// `AutocompleteAgeThreshold()`: the time three days before `now`, which
/// `base::Time::Now()` gives in C++.
pub fn autocomplete_age_threshold(now: Time) -> Time {
    now - TimeDelta::from_days(LOW_QUALITY_MATCH_AGE_LIMIT_IN_DAYS)
}

/// `RowQualifiesAsSignificant(row, threshold)`. When `threshold` is null, the
/// threshold is [`autocomplete_age_threshold`] of `now`, as in C++.
pub fn row_qualifies_as_significant(row: &URLRow, threshold: Time, now: Time) -> bool {
    if row.hidden() {
        return false;
    }
    let real_threshold = if threshold.is_null() {
        autocomplete_age_threshold(now)
    } else {
        threshold
    };
    row.typed_count() >= LOW_QUALITY_MATCH_TYPED_LIMIT
        || row.visit_count() >= LOW_QUALITY_MATCH_VISIT_LIMIT
        || row.last_visit() >= real_threshold
}

/// `URLDatabase`: the URL table, the keyword search terms and the enumerators
/// of the history database.
///
/// Call [`UrlDatabase::create_url_table`] and
/// [`UrlDatabase::create_main_url_index`] before using the other methods.
pub trait UrlDatabase {
    /// The URL functions that the GURL conversions use.
    type Deps: UrlFunctions;

    /// `URLDatabase::GetDB()`: the database for the functions in this
    /// interface.
    fn get_db(&self) -> &dyn UrlDatabaseHost;

    /// The URL functions of the GURL conversions.
    fn url_deps(&self) -> &Self::Deps;

    /// The state that the C++ class keeps in its members.
    fn url_database_state(&self) -> &UrlDatabaseState;

    /// The text services of `NormalizeTerm` and `base::i18n::ToLower`.
    fn text_services(&self) -> &dyn TextServices;

    /// `base::Time::Now()`, which the autocomplete age threshold uses.
    fn clock(&self) -> &dyn Clock;

    /// `url_formatter::IDNToUnicode(host)`. The formatter needs its own IDN
    /// environment, so the implementor supplies it.
    fn host_to_unicode(&self, host: &[u8]) -> Vec<u16>;

    /// `URLDatabase::FillURLRow`, with the URL functions of this database.
    fn fill_url_row(&self, s: &mut Statement, i: &mut URLRow) -> bool {
        fill_url_row(self.url_deps(), s, i)
    }

    /// `URLDatabase::GetURLRow`. Looks up a url given an id. Fills `info` with
    /// the data. Returns true on success and false otherwise.
    fn get_url_row(&self, url_id: UrlId, info: &mut URLRow) -> bool {
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            &format!("SELECT{HISTORY_URL_ROW_FIELDS}FROM urls WHERE id=?"),
        ));
        statement.bind_int64(0, url_id);
        if statement.step() {
            return self.fill_url_row(&mut statement, info);
        }
        false
    }

    /// `URLDatabase::GetURLRows`. Looks up multiple URLs given their IDs.
    /// Clears `url_rows` and populates it with the found rows, keyed by
    /// [`UrlId`]. Returns true on success (even if some IDs were not found).
    fn get_url_rows(&self, url_ids: &[UrlId], url_rows: &mut BTreeMap<UrlId, URLRow>) -> bool {
        url_rows.clear();
        if url_ids.is_empty() {
            return true;
        }
        // 250 items easily fits the default 150-item page size in a single
        // query while staying well below SQLite's max variable limits.
        const BATCH_SIZE: usize = 250;
        // At or below 12 IDs, per-row lookups through `get_url_row`'s cached
        // statement beat preparing an uncached IN statement.
        const MAX_PER_ROW_LOOKUPS: usize = 12;
        // The rows keep their order of arrival. The map keeps the first row of
        // each ID, as `base::flat_map` does when it removes duplicates.
        let mut rows: Vec<(UrlId, URLRow)> = Vec::with_capacity(url_ids.len());
        if url_ids.len() <= MAX_PER_ROW_LOOKUPS {
            for &url_id in url_ids {
                let mut row = URLRow::default();
                if self.get_url_row(url_id, &mut row) {
                    rows.push((row.id(), row));
                }
            }
            // Unlike the batched path below, SQL errors still return true here
            // since the single-row helper returns false for both missing rows
            // and SQL errors.
            *url_rows = first_row_per_id(rows);
            return true;
        }
        for chunk in url_ids.chunks(BATCH_SIZE) {
            let mut sql = String::from("SELECT");
            sql.push_str(HISTORY_URL_ROW_FIELDS);
            sql.push_str("FROM urls WHERE id IN (");
            for j in 0..chunk.len() {
                if j > 0 {
                    sql.push(',');
                }
                sql.push('?');
            }
            sql.push(')');
            let mut statement = Statement::from_ref(self.get_db().get_unique_statement(&sql));
            for (j, &url_id) in chunk.iter().enumerate() {
                statement.bind_int64(j as i32, url_id);
            }
            while statement.step() {
                let mut row = URLRow::default();
                if self.fill_url_row(&mut statement, &mut row) {
                    rows.push((row.id(), row));
                }
            }
            if !statement.succeeded() {
                return false;
            }
        }
        *url_rows = first_row_per_id(rows);
        true
    }

    /// `URLDatabase::GetRowForURL`. Looks up the given URL and if it exists,
    /// fills `info` (when given) with its data and returns its ID. Returns 0
    /// if the URL was not found.
    fn get_row_for_url(&self, url: &GURL, info: Option<&mut URLRow>) -> UrlId {
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            &format!("SELECT{HISTORY_URL_ROW_FIELDS}FROM urls WHERE url=?"),
        ));
        let url_string = gurl_to_database_url(self.url_deps(), url);
        statement.bind_string(0, &url_string);
        if !statement.step() {
            return 0; // No data.
        }
        if let Some(info) = info {
            if !self.fill_url_row(&mut statement, info) {
                return 0; // Invalid URL row.
            }
        }
        statement.column_int64(0)
    }

    /// `URLDatabase::UpdateURLRow`. Given an already-existing row in the URL
    /// table, updates that URL's stats. This can not change the URL. Returns
    /// true on success.
    ///
    /// This does not update the title used for full text indexing.
    fn update_url_row(&self, url_id: UrlId, info: &URLRow) -> bool {
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "UPDATE urls SET title=?,visit_count=?,typed_count=?,last_visit_time=?,hidden=?WHERE id=?",
        ));
        statement.bind_string16(0, info.title());
        statement.bind_int(1, info.visit_count());
        statement.bind_int(2, info.typed_count());
        statement.bind_time(3, info.last_visit());
        statement.bind_int(4, i32::from(info.hidden()));
        statement.bind_int64(5, url_id);
        statement.run() && self.get_db().last_change_count() > 0
    }

    /// `URLDatabase::AddURL`. Adds a line to the URL database with the given
    /// information and returns the newly generated ID (the `id` in `info` is
    /// ignored). Returns 0 on error.
    fn add_url(&self, info: &URLRow) -> UrlId {
        self.add_url_internal(info, false)
    }

    /// `URLDatabase::InsertOrUpdateURLRowByID`. Either adds a new row with the
    /// `id` of `info`, or updates the row with this `id` if there is one.
    /// Returns true on success.
    fn insert_or_update_url_row_by_id(&self, info: &URLRow) -> bool {
        // SQLite does not support INSERT OR UPDATE, however, it does have
        // INSERT OR REPLACE, which is feasible to use: the only constraint is
        // the PRIMARY KEY, so the only row that might get deleted is an old one
        // with the same ID, and every column gets a new value.
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "INSERT OR REPLACE INTO urls \
             (id, url, title, visit_count, typed_count, last_visit_time, hidden) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        ));
        statement.bind_int64(0, info.id());
        statement.bind_string(1, &gurl_to_database_url(self.url_deps(), info.url()));
        statement.bind_string16(2, info.title());
        statement.bind_int(3, info.visit_count());
        statement.bind_int(4, info.typed_count());
        statement.bind_time(5, info.last_visit());
        statement.bind_int(6, i32::from(info.hidden()));
        statement.run()
    }

    /// `URLDatabase::DeleteURLRow`. Deletes the row of the corresponding URL,
    /// and its keyword search terms. Returns true if the row existed and was
    /// deleted.
    fn delete_url_row(&self, id: UrlId) -> bool {
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "DELETE FROM urls WHERE id = ?",
        ));
        statement.bind_int64(0, id);
        if !statement.run() {
            return false;
        }
        !self.url_database_state().has_keyword_search_terms.get()
            || self.delete_keyword_search_term_for_url(id)
    }

    /// `URLDatabase::CreateTemporaryURLTable`. Begins the mass-deleting
    /// operation by creating a temporary URL table. Returns true on success.
    ///
    /// If the temporary table already exists, it is dropped and a new one is
    /// created.
    fn create_temporary_url_table(&self) -> bool {
        self.create_url_table(true)
    }

    /// `URLDatabase::AddTemporaryURL`. Adds a row to the temporary URL table.
    /// Returns the new ID, or 0 on failure.
    fn add_temporary_url(&self, row: &URLRow) -> UrlId {
        self.add_url_internal(row, true)
    }

    /// `URLDatabase::CommitTemporaryURLTable`. Ends the mass-deleting by
    /// replacing the original URL table with the temporary one. Returns true on
    /// success.
    ///
    /// # Panics
    ///
    /// Panics if the temporary table cannot be renamed, as the C++ `NOTREACHED()`
    /// does.
    fn commit_temporary_url_table(&self) -> bool {
        if !self.get_db().execute("DROP TABLE urls") {
            return false;
        }
        assert!(
            self.get_db()
                .execute("ALTER TABLE temp_urls RENAME TO urls"),
            "ALTER TABLE temp_urls RENAME TO urls failed"
        );
        self.create_main_url_index()
    }

    /// `URLDatabase::InitURLEnumeratorForEverything`. Initializes the enumerator
    /// to enumerate all URLs in the database.
    fn init_url_enumerator_for_everything(&self, enumerator: &mut URLEnumerator) -> bool {
        debug_assert!(!enumerator.base.initialized);
        enumerator
            .base
            .statement
            .assign(self.get_db().get_cached_statement(
                StatementId::new(file!(), line!()),
                &format!("SELECT{HISTORY_URL_ROW_FIELDS}FROM urls"),
            ));
        enumerator.base.initialized = enumerator.base.statement.is_valid();
        enumerator.base.statement.is_valid()
    }

    /// `URLDatabase::InitURLEnumeratorForTypedOrSearched`. Initializes the
    /// enumerator to enumerate all URLs that were typed at least once or that
    /// have a keyword search term. Requires the keyword search terms table.
    fn init_url_enumerator_for_typed_or_searched(&self, enumerator: &mut URLEnumerator) -> bool {
        debug_assert!(!enumerator.base.initialized);
        debug_assert!(self.url_database_state().has_keyword_search_terms.get());
        enumerator
            .base
            .statement
            .assign(self.get_db().get_cached_statement(
                StatementId::new(file!(), line!()),
                &format!(
                    "SELECT{HISTORY_URL_ROW_FIELDS}FROM urls WHERE typed_count > 0 OR \
                 id IN (SELECT url_id FROM keyword_search_terms)"
                ),
            ));
        enumerator.base.initialized = enumerator.base.statement.is_valid();
        enumerator.base.statement.is_valid()
    }

    /// `URLDatabase::InitURLEnumeratorForSignificant`. Initializes the
    /// enumerator to enumerate all URLs that are historically significant: ones
    /// typed at least once, visited within 3 days, or visited at least 4 times,
    /// most significant first.
    fn init_url_enumerator_for_significant(&self, enumerator: &mut URLEnumerator) -> bool {
        debug_assert!(!enumerator.base.initialized);
        let sql = format!(
            "SELECT{HISTORY_URL_ROW_FIELDS}FROM urls WHERE hidden = 0 AND \
             (last_visit_time >= ? OR visit_count >= ? OR typed_count >= ?) \
             ORDER BY typed_count DESC, last_visit_time DESC, visit_count DESC"
        );
        enumerator
            .base
            .statement
            .assign(self.get_db().get_unique_statement(&sql));
        enumerator
            .base
            .statement
            .bind_time(0, autocomplete_age_threshold(self.clock().now()));
        enumerator
            .base
            .statement
            .bind_int(1, LOW_QUALITY_MATCH_VISIT_LIMIT);
        enumerator
            .base
            .statement
            .bind_int(2, LOW_QUALITY_MATCH_TYPED_LIMIT);
        enumerator.base.initialized = enumerator.base.statement.is_valid();
        enumerator.base.statement.is_valid()
    }

    /// `URLDatabase::AutocompleteForPrefix`. Fills `results` with URLs matching
    /// the given prefix, sorted by typed count, then visit count, then last
    /// visit (most recent first), up to `max_results`. If `typed_only` is true,
    /// only URLs that have been typed are returned. Returns whether any results
    /// were found.
    fn autocomplete_for_prefix(
        &self,
        prefix: &[u8],
        max_results: usize,
        typed_only: bool,
        results: &mut URLRows,
    ) -> bool {
        results.clear();
        let sql = if typed_only {
            format!(
                "SELECT{HISTORY_URL_ROW_FIELDS}FROM urls \
                 WHERE url >= ? AND url < ? AND hidden = 0 AND typed_count > 0 \
                 ORDER BY typed_count DESC, visit_count DESC, last_visit_time DESC \
                 LIMIT ?"
            )
        } else {
            format!(
                "SELECT{HISTORY_URL_ROW_FIELDS}FROM urls \
                 WHERE url >= ? AND url < ? AND hidden = 0 \
                 ORDER BY typed_count DESC, visit_count DESC, last_visit_time DESC \
                 LIMIT ?"
            )
        };
        let mut statement = Statement::from_ref(
            self.get_db()
                .get_cached_statement(StatementId::new(file!(), line!()), &sql),
        );
        let end_query = upper_bound_string(prefix);
        statement.bind_string(0, prefix);
        statement.bind_string(1, &end_query);
        // `static_cast<int>(max_results)`: the value is truncated, as in C++.
        statement.bind_int(2, max_results as i32);
        while statement.step() {
            let mut info = URLRow::default();
            if self.fill_url_row(&mut statement, &mut info) {
                results.push(info);
            }
        }
        !results.is_empty()
    }

    /// `URLDatabase::IsTypedHost`. Returns true if the database holds a past
    /// typed navigation to a URL on the hostname. If it returns true and
    /// `scheme` is given, `scheme` holds the scheme of one such entry.
    fn is_typed_host(&self, host: &[u8], mut scheme: Option<&mut String>) -> bool {
        const SCHEMES: [&str; 3] = ["http", "https", "ftp"];
        let mut dummy = URLRows::new();
        for known_scheme in SCHEMES {
            let mut scheme_and_host = known_scheme.as_bytes().to_vec();
            scheme_and_host.extend_from_slice(b"://");
            scheme_and_host.extend_from_slice(host);
            let mut with_slash = scheme_and_host.clone();
            with_slash.push(b'/');
            let mut with_colon = scheme_and_host;
            with_colon.push(b':');
            if self.autocomplete_for_prefix(&with_slash, 1, true, &mut dummy)
                || self.autocomplete_for_prefix(&with_colon, 1, true, &mut dummy)
            {
                if let Some(out) = scheme.as_deref_mut() {
                    *out = known_scheme.to_owned();
                }
                return true;
            }
        }
        false
    }

    /// `URLDatabase::FindShortestURLFromBase`. Tries to find the shortest URL
    /// beginning with `base` that strictly prefixes `url`, with at least the
    /// given visit and typed counts. If found, fills `info` and returns true;
    /// otherwise returns false, leaving `info` unchanged. A URL equal to `base`
    /// matches only when `allow_base` is true.
    fn find_shortest_url_from_base(
        &self,
        base: &[u8],
        url: &[u8],
        min_visits: i32,
        min_typed: i32,
        allow_base: bool,
        info: &mut URLRow,
    ) -> bool {
        let sql = format!(
            "SELECT{HISTORY_URL_ROW_FIELDS}FROM urls WHERE url {} ? AND url < :end \
             AND url = substr(:end, 1, length(url)) \
             AND hidden = 0 AND visit_count >= ? AND typed_count >= ? \
             ORDER BY url",
            if allow_base { ">=" } else { ">" }
        );
        let mut statement = Statement::from_ref(self.get_db().get_unique_statement(&sql));
        statement.bind_string(0, base);
        statement.bind_string(1, url); // :end
        statement.bind_int(2, min_visits);
        statement.bind_int(3, min_typed);
        while statement.step() {
            if self.fill_url_row(&mut statement, info) {
                return true;
            }
        }
        false
    }

    /// `URLDatabase::GetURLCountAndLastVisitForPrefix`. Fills `row` (when
    /// given) with the number of URLs and the latest visit time for URLs that
    /// begin with `prefix`. Returns false if `prefix` is empty or the query
    /// fails.
    fn get_url_count_and_last_visit_for_prefix(
        &self,
        prefix: &[u8],
        row: Option<&mut URLCountAndLastVisitRow>,
    ) -> bool {
        if prefix.is_empty() {
            return false;
        }
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "SELECT COUNT(*), MAX(last_visit_time) FROM urls WHERE url >= ? AND url < ?",
        ));
        let end_query = upper_bound_string(prefix);
        statement.bind_string(0, prefix);
        statement.bind_string(1, &end_query);
        if !statement.step() {
            return false;
        }
        if let Some(row) = row {
            row.count = statement.column_int(0);
            row.last_visit_time = statement.column_time(1);
        }
        true
    }

    /// `URLDatabase::GetTextMatches`: a brute force search over the database
    /// for URLs or titles that match `query`, with the default algorithm.
    fn get_text_matches(&self, query: &[u16]) -> URLRows {
        self.get_text_matches_with_algorithm(query, MatchingAlgorithm::Default)
    }

    /// `URLDatabase::GetTextMatchesWithAlgorithm`. As
    /// [`UrlDatabase::get_text_matches`], with `algorithm` as the text matching
    /// algorithm.
    fn get_text_matches_with_algorithm(
        &self,
        query: &[u16],
        algorithm: MatchingAlgorithm,
    ) -> URLRows {
        let query_nodes = parse_query_nodes(query, algorithm);
        let mut results = URLRows::new();
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            &format!("SELECT{HISTORY_URL_ROW_FIELDS}FROM urls WHERE hidden = 0"),
        ));
        while statement.step() {
            let url = self.text_services().to_lower(&statement.column_string16(1));
            let mut query_words = extract_query_words(&url);
            let gurl = GURL::from_utf16(self.url_deps(), &url);
            if gurl.is_valid() {
                let ascii: Vec<u16> = gurl.host().iter().map(|&b| u16::from(b)).collect();
                let utf = self.host_to_unicode(gurl.host());
                if ascii != utf {
                    query_words.extend(extract_query_words(&utf));
                }
            }
            let title = self.text_services().to_lower(&statement.column_string16(2));
            query_words.extend(extract_query_words(&title));
            if does_query_match_words(&query_words, &query_nodes, false) {
                let mut info = URLRow::default();
                if self.fill_url_row(&mut statement, &mut info) {
                    results.push(info);
                }
            }
        }
        results
    }

    /// `URLDatabase::SetKeywordSearchTermsForURL`. Sets the search terms for
    /// the specified URL and keyword. Returns true on success. A term that
    /// already exists for the pair is kept.
    fn set_keyword_search_terms_for_url(
        &self,
        url_id: UrlId,
        keyword_id: KeywordId,
        term: &[u16],
    ) -> bool {
        debug_assert!(url_id != 0 && keyword_id.get_unsafe_value() != 0 && !term.is_empty());
        let mut exist_statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "SELECT term FROM keyword_search_terms WHERE keyword_id = ? AND url_id = ?",
        ));
        exist_statement.bind_int64(0, keyword_id.get_unsafe_value());
        exist_statement.bind_int64(1, url_id);
        if exist_statement.step() {
            return true; // Term already exists, no need to add it.
        }
        if !exist_statement.succeeded() {
            return false;
        }
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "INSERT INTO keyword_search_terms (keyword_id, url_id, term, normalized_term) \
             VALUES (?,?,?,?)",
        ));
        statement.bind_int64(0, keyword_id.get_unsafe_value());
        statement.bind_int64(1, url_id);
        statement.bind_string16(2, term);
        statement.bind_string16(3, &normalize_term(term, self.text_services()));
        statement.run()
    }

    /// `URLDatabase::GetAggregateURLDataForKeywordSearchTerm`. Fills `url_info`
    /// (when given) with the summed visit and typed counts and the latest visit
    /// time of the URLs of `term`. Returns true on success.
    fn get_aggregate_url_data_for_keyword_search_term(
        &self,
        term: &[u16],
        url_info: Option<&mut URLRow>,
    ) -> bool {
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "SELECT SUM(u.visit_count), SUM(u.typed_count), MAX(u.last_visit_time) \
             FROM keyword_search_terms kst JOIN urls u ON kst.url_id = u.id \
             WHERE kst.normalized_term=? GROUP BY kst.normalized_term",
        ));
        statement.bind_string16(0, &normalize_term(term, self.text_services()));
        if !statement.step() {
            return false;
        }
        if let Some(url_info) = url_info {
            url_info.set_visit_count(statement.column_int(0));
            url_info.set_typed_count(statement.column_int(1));
            url_info.set_last_visit(statement.column_time(2));
        }
        true
    }

    /// `URLDatabase::GetKeywordSearchTermRow`. Looks up a keyword search term
    /// given a URL ID, and fills `row` (when given). Returns true on success.
    fn get_keyword_search_term_row(
        &self,
        url_id: UrlId,
        row: Option<&mut KeywordSearchTermRow>,
    ) -> bool {
        debug_assert!(url_id != 0);
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "SELECT keyword_id, term, normalized_term FROM keyword_search_terms WHERE url_id=?",
        ));
        statement.bind_int64(0, url_id);
        if !statement.step() {
            return false;
        }
        if let Some(row) = row {
            row.url_id = url_id;
            row.keyword_id = KeywordId::from_unsafe_value(statement.column_int64(0));
            row.term = statement.column_string16(1);
            row.normalized_term = statement.column_string16(2);
        }
        true
    }

    /// `URLDatabase::GetKeywordSearchTermRows`. Appends to `rows` all keyword
    /// search terms of `term`. Returns true on success.
    fn get_keyword_search_term_rows(
        &self,
        term: &[u16],
        rows: &mut Vec<KeywordSearchTermRow>,
    ) -> bool {
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "SELECT keyword_id, url_id, normalized_term FROM keyword_search_terms WHERE term=?",
        ));
        statement.bind_string16(0, term);
        if !statement.is_valid() {
            return false;
        }
        while statement.step() {
            rows.push(KeywordSearchTermRow {
                url_id: statement.column_int64(1),
                keyword_id: KeywordId::from_unsafe_value(statement.column_int64(0)),
                term: term.to_vec(),
                normalized_term: statement.column_string16(2),
            });
        }
        true
    }

    /// `URLDatabase::DeleteAllSearchTermsForKeyword`. Deletes all search terms
    /// for the keyword that were added by
    /// [`UrlDatabase::set_keyword_search_terms_for_url`].
    fn delete_all_search_terms_for_keyword(&self, keyword_id: KeywordId) {
        debug_assert!(keyword_id.get_unsafe_value() != 0);
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "DELETE FROM keyword_search_terms WHERE keyword_id=?",
        ));
        statement.bind_int64(0, keyword_id.get_unsafe_value());
        statement.run();
    }

    /// `URLDatabase::CreateKeywordSearchTermVisitEnumerator(keyword_id, prefix)`.
    /// Returns an enumerator of the visits whose normalized term starts with
    /// `prefix` for the keyword, ordered by normalized term, then by last visit
    /// time. Returns `None` for keyword 0.
    fn create_keyword_search_term_visit_enumerator_with_prefix(
        &self,
        keyword_id: KeywordId,
        prefix: &[u16],
    ) -> Option<Box<KeywordSearchTermVisitEnumerator>> {
        if keyword_id.get_unsafe_value() == 0 {
            return None;
        }
        let mut enumerator = Box::new(KeywordSearchTermVisitEnumerator::new());
        enumerator
            .statement_mut()
            .assign(self.get_db().get_cached_statement(
                StatementId::new(file!(), line!()),
                "SELECT kst.term, kst.normalized_term, u.visit_count, u.last_visit_time \
             FROM keyword_search_terms kst JOIN urls u ON kst.url_id = u.id \
             WHERE kst.keyword_id = ? AND kst.normalized_term >= ? AND kst.normalized_term < ? \
             ORDER BY kst.normalized_term, u.last_visit_time",
            ));
        let normalized_prefix = collapse_whitespace(&self.text_services().to_lower(prefix), false);
        // `next_prefix.back() = next_prefix.back() + 1`. An empty prefix has no
        // last character, so the upper bound stays empty and no row matches.
        let mut next_prefix = normalized_prefix.clone();
        if let Some(last) = next_prefix.last_mut() {
            *last = last.wrapping_add(1);
        }
        enumerator
            .statement_mut()
            .bind_int64(0, keyword_id.get_unsafe_value());
        enumerator
            .statement_mut()
            .bind_string16(1, &normalized_prefix);
        enumerator.statement_mut().bind_string16(2, &next_prefix);
        let initialized = enumerator.statement_mut().is_valid();
        enumerator.mark_initialized(initialized);
        Some(enumerator)
    }

    /// `URLDatabase::CreateKeywordSearchTermVisitEnumerator(keyword_id)`.
    /// Returns an enumerator of the visits of all non-empty normalized terms of
    /// the keyword, ordered by normalized term, then by last visit time.
    /// Returns `None` for keyword 0.
    fn create_keyword_search_term_visit_enumerator(
        &self,
        keyword_id: KeywordId,
    ) -> Option<Box<KeywordSearchTermVisitEnumerator>> {
        if keyword_id.get_unsafe_value() == 0 {
            return None;
        }
        let mut enumerator = Box::new(KeywordSearchTermVisitEnumerator::new());
        enumerator
            .statement_mut()
            .assign(self.get_db().get_cached_statement(
                StatementId::new(file!(), line!()),
                "SELECT kst.term, kst.normalized_term, u.visit_count, u.last_visit_time \
             FROM keyword_search_terms kst JOIN urls u ON kst.url_id = u.id \
             WHERE kst.keyword_id = ? AND kst.normalized_term <> '' \
             ORDER BY kst.normalized_term, u.last_visit_time",
            ));
        enumerator
            .statement_mut()
            .bind_int64(0, keyword_id.get_unsafe_value());
        let initialized = enumerator.statement_mut().is_valid();
        enumerator.mark_initialized(initialized);
        Some(enumerator)
    }

    /// `URLDatabase::CreateKeywordSearchTermRowEnumerator`. Returns an
    /// enumerator over every row of the keyword search terms table, or `None`
    /// if the table cannot be read.
    fn create_keyword_search_term_row_enumerator(
        &self,
    ) -> Option<Box<KeywordSearchTermRowEnumerator>> {
        debug_assert!(self.url_database_state().has_keyword_search_terms.get());
        let mut enumerator = Box::new(KeywordSearchTermRowEnumerator::new());
        enumerator
            .statement_mut()
            .assign(self.get_db().get_cached_statement(
                StatementId::new(file!(), line!()),
                "SELECT keyword_id, url_id, term, normalized_term FROM keyword_search_terms",
            ));
        if !enumerator.statement_mut().is_valid() {
            return None;
        }
        Some(enumerator)
    }

    /// `URLDatabase::InsertKeywordSearchTermRow`. Inserts `row` verbatim into
    /// the keyword search terms table, without normalizing the term or checking
    /// for an existing row. Returns true on success.
    fn insert_keyword_search_term_row(&self, row: &KeywordSearchTermRow) -> bool {
        debug_assert!(self.url_database_state().has_keyword_search_terms.get());
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "INSERT INTO keyword_search_terms (keyword_id, url_id, term, normalized_term) \
             VALUES (?,?,?,?)",
        ));
        statement.bind_int64(0, row.keyword_id.get_unsafe_value());
        statement.bind_int64(1, row.url_id);
        statement.bind_string16(2, &row.term);
        statement.bind_string16(3, &row.normalized_term);
        statement.run()
    }

    /// `URLDatabase::DeleteKeywordSearchTerm`. Deletes all searches matching
    /// `term`. Returns true on success.
    fn delete_keyword_search_term(&self, term: &[u16]) -> bool {
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "DELETE FROM keyword_search_terms WHERE term=?",
        ));
        statement.bind_string16(0, term);
        statement.run()
    }

    /// `URLDatabase::DeleteKeywordSearchTermForNormalizedTerm`. Deletes the
    /// search that corresponds to `normalized_term` for the keyword.
    fn delete_keyword_search_term_for_normalized_term(
        &self,
        keyword_id: KeywordId,
        normalized_term: &[u16],
    ) -> bool {
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "DELETE FROM keyword_search_terms WHERE keyword_id = ? AND normalized_term=?",
        ));
        statement.bind_int64(0, keyword_id.get_unsafe_value());
        statement.bind_string16(1, normalized_term);
        statement.run()
    }

    /// `URLDatabase::DeleteKeywordSearchTermForURL`. Deletes any search that
    /// corresponds to `url_id`.
    fn delete_keyword_search_term_for_url(&self, url_id: UrlId) -> bool {
        let mut statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "DELETE FROM keyword_search_terms WHERE url_id=?",
        ));
        statement.bind_int64(0, url_id);
        statement.run()
    }

    /// `URLDatabase::DropStarredIDFromURLs`. Drops the starred_id column from
    /// urls, returning true on success. Does nothing (and returns true) if the
    /// urls table has no starred_id column.
    fn drop_starred_id_from_urls(&self) -> bool {
        if !self.get_db().does_column_exist("urls", "starred_id") {
            return true; // urls is already updated, no need to continue.
        }
        self.recreate_url_table_with_all_contents()
    }

    /// `URLDatabase::CreateURLTable`. Creates the URL table, or the temporary
    /// one when `is_temporary` is true. The regular table is left alone when it
    /// exists already.
    fn create_url_table(&self, is_temporary: bool) -> bool {
        let name = if is_temporary { "temp_urls" } else { "urls" };
        if self.get_db().does_table_exist(name) {
            if !is_temporary {
                return true;
            }
            assert!(
                self.get_db().execute("DROP TABLE temp_urls"),
                "DROP TABLE temp_urls failed"
            );
        }
        let sql = format!(
            "CREATE TABLE {name}(id INTEGER PRIMARY KEY AUTOINCREMENT,\
             url LONGVARCHAR,\
             title LONGVARCHAR,\
             visit_count INTEGER DEFAULT 0 NOT NULL,\
             typed_count INTEGER DEFAULT 0 NOT NULL,\
             last_visit_time INTEGER NOT NULL,\
             hidden INTEGER DEFAULT 0 NOT NULL)"
        );
        self.get_db().execute(&sql)
    }

    /// `URLDatabase::CreateMainURLIndex`. Creates the index over URLs, so that
    /// a lookup by URL is quick.
    fn create_main_url_index(&self) -> bool {
        self.get_db()
            .execute("CREATE INDEX IF NOT EXISTS urls_url_index ON urls (url)")
    }

    /// `URLDatabase::RecreateURLTableWithAllContents`. Recreates the URL table
    /// and keeps all existing contents.
    ///
    /// # Panics
    ///
    /// Panics if the temporary table cannot be created, as the C++
    /// `NOTREACHED()` does.
    fn recreate_url_table_with_all_contents(&self) -> bool {
        assert!(
            self.create_temporary_url_table(),
            "CreateTemporaryURLTable() failed"
        );
        if !self.get_db().execute(
            "INSERT INTO temp_urls (id, url, title, visit_count, typed_count, \
             last_visit_time, hidden) \
             SELECT id, url, title, visit_count, typed_count, last_visit_time, \
             hidden FROM urls",
        ) {
            if let Some(error_message) = self.get_db().get_error_message() {
                RECREATE_URL_TABLE_DESCRIPTION.set(error_message.as_bytes());
            }
            return false;
        }
        self.commit_temporary_url_table()
    }

    /// `URLDatabase::InitKeywordSearchTermsTable`. Ensures the keyword search
    /// terms table exists.
    fn init_keyword_search_terms_table(&self) -> bool {
        self.url_database_state().has_keyword_search_terms.set(true);
        if !self.get_db().does_table_exist("keyword_search_terms") {
            // The indices are created only when the table was created.
            let created = self.get_db().execute(
                "CREATE TABLE keyword_search_terms (\
                 keyword_id INTEGER NOT NULL,\
                 url_id INTEGER NOT NULL,\
                 term LONGVARCHAR NOT NULL,\
                 normalized_term LONGVARCHAR NOT NULL)",
            ) && self.create_keyword_search_terms_indices();
            if !created {
                return false;
            }
        }
        true
    }

    /// `URLDatabase::CreateKeywordSearchTermsIndices`. Creates the indices used
    /// for keyword search terms.
    fn create_keyword_search_terms_indices(&self) -> bool {
        if !self.get_db().execute(
            "CREATE INDEX IF NOT EXISTS keyword_search_terms_index1 ON \
             keyword_search_terms (keyword_id, normalized_term)",
        ) {
            return false;
        }
        if !self.get_db().execute(
            "CREATE INDEX IF NOT EXISTS keyword_search_terms_index2 ON \
             keyword_search_terms (url_id)",
        ) {
            return false;
        }
        self.get_db().execute(
            "CREATE INDEX IF NOT EXISTS keyword_search_terms_index3 ON \
             keyword_search_terms (term)",
        )
    }

    /// `URLDatabase::DropKeywordSearchTermsTable`. Deletes the keyword search
    /// terms table.
    fn drop_keyword_search_terms_table(&self) -> bool {
        self.get_db().execute("DROP TABLE keyword_search_terms")
    }

    /// `URLDatabase::AddURLInternal`. Inserts the URL row into the URLs table,
    /// or into the temporary table when `is_temporary` is true. The `id` of
    /// `info` is ignored. Returns the new ID, or 0 on error.
    fn add_url_internal(&self, info: &URLRow, is_temporary: bool) -> UrlId {
        let sql = if is_temporary {
            "INSERT INTO temp_urls (url, title, visit_count, typed_count, \
             last_visit_time, hidden) VALUES (?,?,?,?,?,?)"
        } else {
            "INSERT INTO urls (url, title, visit_count, typed_count, \
             last_visit_time, hidden) VALUES (?,?,?,?,?,?)"
        };
        let mut statement = Statement::from_ref(
            self.get_db()
                .get_cached_statement(StatementId::new(file!(), line!()), sql),
        );
        statement.bind_string(0, &gurl_to_database_url(self.url_deps(), info.url()));
        statement.bind_string16(1, info.title());
        statement.bind_int(2, info.visit_count());
        statement.bind_int(3, info.typed_count());
        statement.bind_time(4, info.last_visit());
        statement.bind_int(5, i32::from(info.hidden()));
        if !statement.run() {
            return 0;
        }
        self.get_db().last_insert_row_id()
    }

    /// `URLDatabase::URLTableContainsAutoincrement`. Returns true if the urls
    /// table's schema contains "AUTOINCREMENT". False if the table does not
    /// contain it, or the table is not created.
    fn url_table_contains_autoincrement(&self) -> bool {
        let mut statement = Statement::from_ref(self.get_db().get_unique_statement(
            "SELECT sql FROM sqlite_schema WHERE type = 'table' AND name = 'urls'",
        ));
        // urls table does not exist.
        if !statement.step() {
            return false;
        }
        let urls_schema = statement.column_string_view(0);
        // "AUTOINCREMENT" can be used only for "INTEGER PRIMARY KEY", so the
        // whole schema is checked, as in C++.
        contains_subslice(&urls_schema, b"AUTOINCREMENT")
    }

    /// `URLDatabase::MigrateKeywordsSearchTermsLowerTermColumn`. Replaces the
    /// lower_term column of the keyword search terms table with
    /// `normalized_term`, which holds the term in lower case with whitespace
    /// collapsed. Used to migrate to version 42.
    fn migrate_keywords_search_terms_lower_term_column(&self) -> bool {
        // Create a temporary keyword search terms table.
        if !self.get_db().execute(
            "CREATE TABLE temp_keyword_search_terms (\
             keyword_id INTEGER NOT NULL,\
             url_id INTEGER NOT NULL,\
             term LONGVARCHAR NOT NULL,\
             normalized_term LONGVARCHAR NOT NULL)",
        ) {
            return false;
        }
        // Extract rows from the keyword search terms table, convert lower_term
        // to normalized_term, and insert them into the temporary table.
        let mut select_statement = Statement::from_ref(self.get_db().get_cached_statement(
            StatementId::new(file!(), line!()),
            "SELECT keyword_id, url_id, lower_term, term FROM keyword_search_terms",
        ));
        while select_statement.step() {
            let mut insert_statement = Statement::from_ref(self.get_db().get_cached_statement(
                StatementId::new(file!(), line!()),
                "INSERT INTO temp_keyword_search_terms \
                 (keyword_id, url_id, term, normalized_term) VALUES (?,?,?,?)",
            ));
            insert_statement.bind_int64(0, select_statement.column_int64(0));
            insert_statement.bind_int64(1, select_statement.column_int64(1));
            insert_statement.bind_string16(2, &select_statement.column_string16(3));
            insert_statement.bind_string16(
                3,
                &collapse_whitespace(&select_statement.column_string16(2), false),
            );
            if !insert_statement.run() {
                return false;
            }
        }
        if !select_statement.succeeded() {
            return false;
        }
        // Replace the keyword search terms table with the temporary one.
        if !self.get_db().execute("DROP TABLE keyword_search_terms") {
            return false;
        }
        if !self
            .get_db()
            .execute("ALTER TABLE temp_keyword_search_terms RENAME TO keyword_search_terms")
        {
            return false;
        }
        // Index the table. This is faster than creating the index first and
        // then inserting into it.
        self.create_keyword_search_terms_indices();
        true
    }
}

/// Keeps the first row of each ID, in ID order, as `base::flat_map` does when
/// it is built from a sequence with duplicate keys.
fn first_row_per_id(rows: Vec<(UrlId, URLRow)>) -> BTreeMap<UrlId, URLRow> {
    let mut map = BTreeMap::new();
    for (id, row) in rows {
        map.entry(id).or_insert(row);
    }
    map
}

/// True if `haystack` contains `needle` as a contiguous part.
fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}
