// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/url_database_unittest.cc`: the 18
//! tests of `URLDatabaseTest`, against [`crate::url_database_fake::FakeDatabase`].

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use components_history_s1::features::{
    ORGANIC_REPEATABLE_QUERIES, REPEATABLE_QUERIES_IGNORE_DUPLICATE_VISITS,
    REPEATABLE_QUERIES_MIN_VISIT_COUNT,
};
use components_history_s1::keyword_id::KeywordId;
use components_history_s1::url_row::{URLRow, UrlId};
use components_history_s2::keyword_search_term::{
    KeywordSearchTermRow, KeywordSearchTermVisitEnumerator, KeywordSearchTermVisitList,
};
use components_leveldb_proto_s2::keyword_search_term_util::{
    get_autocomplete_search_terms_from_enumerator, get_most_repeated_search_terms_from_enumerator,
    SearchTermRankingPolicy,
};
use components_segmentation_platform_s5::history::core::browser::segment_scorer::{
    LocalTimeZone, UtcTimeZone,
};
use sql_s2::statement::Statement;
use third_party_api::icu::{TextServices, WordSegment};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

use crate::url_database::RECREATE_URL_TABLE_DESCRIPTION;
use crate::url_database::{
    URLCountAndLastVisitRow, URLEnumerator, UrlDatabase, UrlDatabaseHost, UrlDatabaseState,
    LOW_QUALITY_MATCH_AGE_LIMIT_IN_DAYS, LOW_QUALITY_MATCH_TYPED_LIMIT,
    LOW_QUALITY_MATCH_VISIT_LIMIT,
};
use crate::url_database_fake::FakeDatabase;

/// The text services of the tests. Lower case is Rust's Unicode mapping, and
/// words are not segmented.
struct TestText;

impl TextServices for TestText {
    fn word_segments(&self, _text: &[u16]) -> Option<Vec<WordSegment>> {
        None
    }

    fn to_lower(&self, text: &[u16]) -> Vec<u16> {
        String::from_utf16_lossy(text)
            .to_lowercase()
            .encode_utf16()
            .collect()
    }

    fn string_search_ignoring_case_and_accents(
        &self,
        find_this: &[u16],
        in_this: &[u16],
    ) -> Option<(usize, usize)> {
        let find = self.to_lower(find_this);
        let text = self.to_lower(in_this);
        if find.is_empty() {
            return Some((0, 0));
        }
        text.windows(find.len())
            .position(|w| w == find.as_slice())
            .map(|index| (index, find.len()))
    }
}

/// `URLDatabaseTest`: the URL database over a fresh fake database, with the
/// tables that `SetUp()` creates.
struct Fixture {
    db: Rc<FakeDatabase>,
    state: UrlDatabaseState,
    text: TestText,
    clock: TestClock,
    deps: Url<'static>,
}

impl UrlDatabase for Fixture {
    type Deps = Url<'static>;

    fn get_db(&self) -> &dyn UrlDatabaseHost {
        self.db.as_ref()
    }

    fn url_deps(&self) -> &Self::Deps {
        &self.deps
    }

    fn url_database_state(&self) -> &UrlDatabaseState {
        &self.state
    }

    fn text_services(&self) -> &dyn TextServices {
        &self.text
    }

    fn clock(&self) -> &dyn Clock {
        &self.clock
    }

    fn host_to_unicode(&self, host: &[u8]) -> Vec<u16> {
        // The tests do not use internationalized host names.
        host.iter().map(|&b| u16::from(b)).collect()
    }
}

impl Fixture {
    /// `URLDatabaseTest::SetUp()`.
    fn new() -> Self {
        let fx = Self {
            db: FakeDatabase::new(),
            state: UrlDatabaseState::new(),
            text: TestText,
            clock: TestClock::default(),
            deps: Url::default(),
        };
        assert!(fx.create_url_table(false));
        assert!(fx.create_main_url_index());
        assert!(fx.init_keyword_search_terms_table());
        assert!(fx.create_keyword_search_terms_indices());
        fx
    }

    /// `CreateVersion33URLTable()`: the urls table of version 33, which has no
    /// AUTOINCREMENT.
    fn create_version_33_url_table(&self) {
        assert!(self.get_db().execute("DROP TABLE urls"));
        assert!(self.get_db().execute(
            "CREATE TABLE urls (\
             id INTEGER PRIMARY KEY,\
             url LONGVARCHAR,\
             title LONGVARCHAR,\
             visit_count INTEGER DEFAULT 0 NOT NULL,\
             typed_count INTEGER DEFAULT 0 NOT NULL,\
             last_visit_time INTEGER NOT NULL,\
             hidden INTEGER DEFAULT 0 NOT NULL,\
             favicon_id INTEGER DEFAULT 0 NOT NULL)"
        ));
    }

    fn now(&self) -> Time {
        self.clock.now()
    }

    /// `GURL(spec)`.
    fn gurl(&self, spec: &str) -> GURL {
        GURL::from_bytes(&self.deps, spec.as_bytes())
    }

    /// `URLRow(GURL(spec))`.
    fn row(&self, spec: &str) -> URLRow {
        URLRow::from_url(self.gurl(spec))
    }

    /// `GetDB().GetUniqueStatement(sql)` with `Step()` and the first column.
    fn count_of(&self, sql: &str) -> i32 {
        let mut statement = Statement::from_ref(self.get_db().get_unique_statement(sql));
        assert!(statement.step());
        statement.column_int(0)
    }

    /// `GetURLRow`'s id as the tests look it up: `GetRowForURL` with no info.
    fn id_of(&self, spec: &str) -> UrlId {
        self.get_row_for_url(&self.gurl(spec), None)
    }

    /// `GetRowForURL(url, &info)`.
    fn info_of(&self, spec: &str) -> Option<URLRow> {
        let mut info = URLRow::default();
        if self.get_row_for_url(&self.gurl(spec), Some(&mut info)) == 0 {
            return None;
        }
        Some(info)
    }

    /// `GetAutocompleteSearchTermsFromEnumerator` with the recency or frecency
    /// policy.
    fn autocomplete_terms(
        &self,
        enumerator: &mut KeywordSearchTermVisitEnumerator,
        count: usize,
        policy: SearchTermRankingPolicy,
    ) -> KeywordSearchTermVisitList {
        let mut matches = KeywordSearchTermVisitList::new();
        get_autocomplete_search_terms_from_enumerator(
            enumerator,
            count,
            policy,
            self.now(),
            &mut matches,
        );
        matches
    }
}

/// `IsURLRowEqual`: the times may differ by up to one second, since the
/// database stores them with less precision.
fn is_url_row_equal(a: &URLRow, b: &URLRow) -> bool {
    a.title() == b.title()
        && a.visit_count() == b.visit_count()
        && a.typed_count() == b.typed_count()
        && a.last_visit() - b.last_visit() <= TimeDelta::from_secs(1)
        && a.hidden() == b.hidden()
}

/// `MatchesSearchTerm`: checks each field of a keyword search term row.
fn assert_search_term(
    row: &KeywordSearchTermRow,
    keyword_id: KeywordId,
    url_id: UrlId,
    term: &str,
    normalized_term: &str,
) {
    assert_eq!(row.keyword_id, keyword_id);
    assert_eq!(row.url_id, url_id);
    assert_eq!(row.term, utf16(term));
    assert_eq!(row.normalized_term, utf16(normalized_term));
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn kw(id: i64) -> KeywordId {
    KeywordId::from_unsafe_value(id)
}

/// `AddAndUpdateURL`: adds, queries, updates and upserts URL rows.
#[test]
fn add_and_update_url() {
    let fx = Fixture::new();
    let now = fx.now();
    // First, add two URLs.
    let mut url_info1 = fx.row("http://www.google.com/");
    url_info1.set_title(&utf16("Google"));
    url_info1.set_visit_count(4);
    url_info1.set_typed_count(2);
    url_info1.set_last_visit(now - TimeDelta::from_days(1));
    url_info1.set_hidden(false);
    let id1_initially = fx.add_url(&url_info1);
    assert_ne!(id1_initially, 0);

    let mut url_info2 = fx.row("http://mail.google.com/");
    url_info2.set_title(&utf16("Google Mail"));
    url_info2.set_visit_count(3);
    url_info2.set_typed_count(0);
    url_info2.set_last_visit(now - TimeDelta::from_days(2));
    url_info2.set_hidden(true);
    assert_ne!(fx.add_url(&url_info2), 0);

    // Query both of them.
    let info = fx.info_of("http://www.google.com/").expect("row 1");
    assert!(is_url_row_equal(&url_info1, &info));
    let id2 = fx.id_of("http://mail.google.com/");
    assert_ne!(id2, 0);
    let info2 = fx.info_of("http://mail.google.com/").expect("row 2");
    assert!(is_url_row_equal(&url_info2, &info2));

    // Update the second.
    url_info2.set_title(&utf16("Google Mail Too"));
    url_info2.set_visit_count(4);
    url_info2.set_typed_count(1);
    url_info2.set_typed_count(91011);
    url_info2.set_hidden(false);
    assert!(fx.update_url_row(id2, &url_info2));

    // Make sure it got updated.
    let info2 = fx
        .info_of("http://mail.google.com/")
        .expect("updated row 2");
    assert!(is_url_row_equal(&url_info2, &info2));

    // Try updating a non-existing row. This should fail and have no effects.
    let mut url_info3 = fx.row("http://youtube.com/");
    url_info3.set_id(42);
    assert!(!fx.update_url_row(url_info3.id(), &url_info3));
    assert_eq!(fx.id_of("http://youtube.com/"), 0);

    // Update an existing URL and insert a new one using the upsert operation.
    url_info1.set_id(id1_initially);
    url_info1.set_title(&utf16("Google Again!"));
    url_info1.set_visit_count(5);
    url_info1.set_typed_count(3);
    url_info1.set_last_visit(fx.now());
    url_info1.set_hidden(true);
    assert!(fx.insert_or_update_url_row_by_id(&url_info1));

    let mut url_info4 = fx.row("http://maps.google.com/");
    url_info4.set_id(43);
    url_info4.set_title(&utf16("Google Maps"));
    url_info4.set_visit_count(7);
    url_info4.set_typed_count(6);
    url_info4.set_last_visit(now - TimeDelta::from_days(3));
    url_info4.set_hidden(false);
    assert!(fx.insert_or_update_url_row_by_id(&url_info4));

    // Query both of these as well.
    let id1 = fx.id_of("http://www.google.com/");
    assert_eq!(id1_initially, id1);
    let info = fx.info_of("http://www.google.com/").expect("row 1 again");
    assert!(is_url_row_equal(&url_info1, &info));
    let id4 = fx.id_of("http://maps.google.com/");
    assert_eq!(43, id4);
    let info4 = fx.info_of("http://maps.google.com/").expect("row 4");
    assert!(is_url_row_equal(&url_info4, &info4));

    // Query a nonexistent URL.
    assert_eq!(0, fx.id_of("http://news.google.com/"));
}

/// Adds a row with a URL and its visit, and sets its keyword search term.
fn add_search(
    fx: &Fixture,
    spec: &str,
    visits: i32,
    last_visit: Time,
    keyword: i64,
    term: &str,
) -> UrlId {
    let mut row = fx.row(spec);
    row.set_visit_count(visits);
    row.set_last_visit(last_visit);
    let id = fx.add_url(&row);
    assert_ne!(id, 0);
    assert!(fx.set_keyword_search_terms_for_url(id, kw(keyword), &utf16(term)));
    id
}

/// `KeywordSearchTerms_Prefix`: the prefix enumerator, and deleting a keyword.
#[test]
fn keyword_search_terms_prefix() {
    let fx = Fixture::new();
    let keyword_id = kw(100);
    // Choose the local midnight of yesterday as the baseline for the time.
    let local_midnight = UtcTimeZone.local_midnight(fx.now()) - TimeDelta::from_days(1);
    add_search(
        &fx,
        "https://www.google.com/search?q=Foo&num=1",
        1,
        local_midnight + TimeDelta::from_hours(1),
        100,
        "Foo",
    );
    add_search(
        &fx,
        "https://www.google.com/search?q=FOo&num=2",
        1,
        local_midnight + TimeDelta::from_hours(2),
        100,
        "FOo",
    );
    let foo_url_3_id = add_search(
        &fx,
        "https://www.google.com/search?q=FOO&num=3",
        1,
        local_midnight + TimeDelta::from_hours(3),
        100,
        "FOO",
    );
    add_search(
        &fx,
        "https://www.google.com/search?q=BAR&num=4",
        1,
        local_midnight + TimeDelta::from_hours(4),
        100,
        "BAR",
    );
    let food_url_1_id = add_search(
        &fx,
        "https://www.google.com/search?q=Food&num=1",
        1,
        local_midnight + TimeDelta::from_hours(5),
        100,
        "Food",
    );

    // Make sure we get "food" and "foo" back with the last term and visit time
    // that generated the normalized search terms.
    let mut enumerator_1 = fx
        .create_keyword_search_term_visit_enumerator_with_prefix(keyword_id, &utf16("f"))
        .expect("enumerator 1");
    let matches = fx.autocomplete_terms(
        &mut enumerator_1,
        usize::MAX,
        SearchTermRankingPolicy::Recency,
    );
    assert_eq!(2, matches.len());
    assert_eq!(utf16("Food"), matches[0].term);
    assert_eq!(utf16("food"), matches[0].normalized_term);
    assert_eq!(1, matches[0].visit_count);
    assert_eq!(
        local_midnight + TimeDelta::from_hours(5),
        matches[0].last_visit_time
    );
    assert_eq!(utf16("FOO"), matches[1].term);
    assert_eq!(utf16("foo"), matches[1].normalized_term);
    assert_eq!(3, matches[1].visit_count);
    assert_eq!(
        local_midnight + TimeDelta::from_hours(3),
        matches[1].last_visit_time
    );

    // Make sure we get only as many search terms as requested in the expected
    // order.
    let mut enumerator_2 = fx
        .create_keyword_search_term_visit_enumerator_with_prefix(keyword_id, &utf16("f"))
        .expect("enumerator 2");
    let matches = fx.autocomplete_terms(&mut enumerator_2, 1, SearchTermRankingPolicy::Recency);
    assert_eq!(1, matches.len());
    assert_eq!(utf16("Food"), matches[0].term);
    assert_eq!(utf16("food"), matches[0].normalized_term);
    assert_eq!(1, matches[0].visit_count);

    let mut row = KeywordSearchTermRow::default();
    assert!(fx.get_keyword_search_term_row(foo_url_3_id, Some(&mut row)));
    assert_eq!(keyword_id, row.keyword_id);
    assert_eq!(foo_url_3_id, row.url_id);
    assert_eq!(utf16("FOO"), row.term);
    assert!(fx.get_keyword_search_term_row(food_url_1_id, Some(&mut row)));
    assert_eq!(keyword_id, row.keyword_id);
    assert_eq!(food_url_1_id, row.url_id);
    assert_eq!(utf16("Food"), row.term);

    // Delete all the search terms for the keyword.
    fx.delete_all_search_terms_for_keyword(keyword_id);

    // Make sure we get nothing back.
    let mut enumerator_3 = fx
        .create_keyword_search_term_visit_enumerator_with_prefix(keyword_id, &utf16("f"))
        .expect("enumerator 3");
    let matches = fx.autocomplete_terms(
        &mut enumerator_3,
        usize::MAX,
        SearchTermRankingPolicy::Recency,
    );
    assert_eq!(0, matches.len());
    assert!(!fx.get_keyword_search_term_row(foo_url_3_id, Some(&mut row)));
}

/// `KeywordSearchTerms_ZeroPrefix`: the enumerator without a prefix, ranked by
/// frecency, and the rows that remain after a delete.
#[test]
fn keyword_search_terms_zero_prefix() {
    let fx = Fixture::new();
    let keyword_id = kw(100);
    let local_midnight = UtcTimeZone.local_midnight(fx.now()) - TimeDelta::from_days(1);
    add_search(
        &fx,
        "https://www.google.com/search?q=Foo&num=1",
        1,
        local_midnight + TimeDelta::from_hours(1),
        100,
        "Foo",
    );
    add_search(
        &fx,
        "https://www.google.com/search?q=FOo&num=2",
        1,
        local_midnight + TimeDelta::from_hours(2),
        100,
        "FOo",
    );
    let foo_url_3_id = add_search(
        &fx,
        "https://www.google.com/search?q=FOO&num=3",
        1,
        local_midnight + TimeDelta::from_hours(3),
        100,
        "FOO",
    );
    let bar_url_1_id = add_search(
        &fx,
        "https://www.google.com/search?q=BAR&num=4",
        1,
        local_midnight + TimeDelta::from_hours(4),
        100,
        "BAR",
    );
    // This search will be ignored for being too close to previous search.
    add_search(
        &fx,
        "https://www.google.com/search?q=foo&num=4",
        1,
        local_midnight + TimeDelta::from_hours(3),
        100,
        "foo",
    );

    // Make sure we get both "foo" and "bar" back. "foo" should come first since
    // it has more visits and thus a higher frecency score.
    let mut enumerator_1 = fx
        .create_keyword_search_term_visit_enumerator(keyword_id)
        .expect("enumerator 1");
    let matches = fx.autocomplete_terms(
        &mut enumerator_1,
        usize::MAX,
        SearchTermRankingPolicy::Frecency,
    );
    assert_eq!(2, matches.len());
    assert_eq!(utf16("FOO"), matches[0].term);
    assert_eq!(utf16("foo"), matches[0].normalized_term);
    assert_eq!(3, matches[0].visit_count);
    assert_eq!(
        local_midnight + TimeDelta::from_hours(3),
        matches[0].last_visit_time
    );
    assert_eq!(utf16("BAR"), matches[1].term);
    assert_eq!(utf16("bar"), matches[1].normalized_term);
    assert_eq!(1, matches[1].visit_count);
    assert_eq!(
        local_midnight + TimeDelta::from_hours(4),
        matches[1].last_visit_time
    );

    // Make sure we get only as many search terms as requested in the expected
    // order.
    let mut enumerator_2 = fx
        .create_keyword_search_term_visit_enumerator(keyword_id)
        .expect("enumerator 2");
    let matches = fx.autocomplete_terms(&mut enumerator_2, 1, SearchTermRankingPolicy::Frecency);
    assert_eq!(1, matches.len());
    assert_eq!(utf16("FOO"), matches[0].term);
    assert_eq!(utf16("foo"), matches[0].normalized_term);
    assert_eq!(3, matches[0].visit_count);
    assert_eq!(
        local_midnight + TimeDelta::from_hours(3),
        matches[0].last_visit_time
    );

    let mut row = KeywordSearchTermRow::default();
    assert!(fx.get_keyword_search_term_row(foo_url_3_id, Some(&mut row)));
    assert_eq!(keyword_id, row.keyword_id);
    assert_eq!(foo_url_3_id, row.url_id);
    assert_eq!(utf16("FOO"), row.term);
    assert!(fx.get_keyword_search_term_row(bar_url_1_id, Some(&mut row)));
    assert_eq!(keyword_id, row.keyword_id);
    assert_eq!(bar_url_1_id, row.url_id);
    assert_eq!(utf16("BAR"), row.term);

    // Delete all the search terms for the keyword.
    fx.delete_all_search_terms_for_keyword(keyword_id);

    // Make sure we get nothing back.
    let mut enumerator_3 = fx
        .create_keyword_search_term_visit_enumerator(keyword_id)
        .expect("enumerator 3");
    let matches = fx.autocomplete_terms(
        &mut enumerator_3,
        usize::MAX,
        SearchTermRankingPolicy::Frecency,
    );
    assert_eq!(0, matches.len());
    assert!(!fx.get_keyword_search_term_row(foo_url_3_id, Some(&mut row)));
}

/// `KeywordSearchTerms_MostRepeated`: the most repeated terms, with the
/// repeatable queries feature enabled.
#[test]
fn keyword_search_terms_most_repeated() {
    let mut features = FeatureList::default();
    features.set_enabled(&ORGANIC_REPEATABLE_QUERIES, true);
    features.set_param(
        &ORGANIC_REPEATABLE_QUERIES,
        REPEATABLE_QUERIES_IGNORE_DUPLICATE_VISITS.name,
        "false",
    );
    features.set_param(
        &ORGANIC_REPEATABLE_QUERIES,
        REPEATABLE_QUERIES_MIN_VISIT_COUNT.name,
        "1",
    );
    let fx = Fixture::new();
    let keyword_id = kw(100);
    // Choose the local midnight of yesterday as the baseline for the time.
    let local_midnight = UtcTimeZone.local_midnight(fx.now()) - TimeDelta::from_days(1);
    let day = TimeDelta::from_days(1);
    let hour = TimeDelta::from_hours;
    add_search(
        &fx,
        "https://www.google.com/search?q=foo&num=1",
        1,
        local_midnight - day + hour(1),
        100,
        "foo",
    );
    add_search(
        &fx,
        "https://www.google.com/search?q=bar&num=1",
        1,
        local_midnight - day + hour(2),
        100,
        "bar",
    );
    add_search(
        &fx,
        "https://www.google.com/search?q=Bar&num=2",
        1,
        local_midnight - day + hour(3),
        100,
        "Bar",
    );
    add_search(
        &fx,
        "https://www.google.com/search?q=Foo&num=2",
        1,
        local_midnight - day + hour(4),
        100,
        "Foo",
    );
    // This search will be ignored for having a visit count of 0.
    add_search(
        &fx,
        "https://www.google.com/search?q=BAr&num=3",
        0,
        local_midnight + hour(1),
        100,
        "BAr",
    );
    // This search will be ignored for having a visit count of 0.
    add_search(
        &fx,
        "https://www.google.com/search?q=FOo&num=3",
        0,
        local_midnight + hour(2),
        100,
        "FOo",
    );
    let bar_url_4_id = add_search(
        &fx,
        "https://www.google.com/search?q=BAR&num=4",
        1,
        local_midnight + hour(3),
        100,
        "BAR",
    );
    let foo_url_4_id = add_search(
        &fx,
        "https://www.google.com/search?q=FOO&num=4",
        1,
        local_midnight + hour(4),
        100,
        "FOO",
    );

    let mut enumerator_1 = fx
        .create_keyword_search_term_visit_enumerator(keyword_id)
        .expect("enumerator 1");
    let mut matches = KeywordSearchTermVisitList::new();
    get_most_repeated_search_terms_from_enumerator(
        &mut enumerator_1,
        usize::MAX,
        &features,
        &UtcTimeZone,
        fx.now(),
        &mut matches,
    );
    assert_eq!(2, matches.len());
    assert_eq!(matches[0].score, matches[1].score);
    assert_eq!(utf16("BAR"), matches[0].term);
    assert_eq!(utf16("bar"), matches[0].normalized_term);
    assert_eq!(utf16("FOO"), matches[1].term);
    assert_eq!(utf16("foo"), matches[1].normalized_term);

    let mut enumerator_2 = fx
        .create_keyword_search_term_visit_enumerator(keyword_id)
        .expect("enumerator 2");
    matches.clear();
    get_most_repeated_search_terms_from_enumerator(
        &mut enumerator_2,
        1,
        &features,
        &UtcTimeZone,
        fx.now(),
        &mut matches,
    );
    assert_eq!(1, matches.len());
    assert_eq!(utf16("BAR"), matches[0].term);
    assert_eq!(utf16("bar"), matches[0].normalized_term);

    let mut row = KeywordSearchTermRow::default();
    assert!(fx.get_keyword_search_term_row(foo_url_4_id, Some(&mut row)));
    assert!(fx.get_keyword_search_term_row(bar_url_4_id, Some(&mut row)));

    fx.delete_all_search_terms_for_keyword(keyword_id);
    assert!(!fx.get_keyword_search_term_row(foo_url_4_id, Some(&mut row)));
    assert!(!fx.get_keyword_search_term_row(bar_url_4_id, Some(&mut row)));

    let mut enumerator_3 = fx
        .create_keyword_search_term_visit_enumerator(keyword_id)
        .expect("enumerator 3");
    matches.clear();
    get_most_repeated_search_terms_from_enumerator(
        &mut enumerator_3,
        usize::MAX,
        &features,
        &UtcTimeZone,
        fx.now(),
        &mut matches,
    );
    assert_eq!(0, matches.len());
}

/// `DeleteURLDeletesKeywordSearchTermVisit`: deleting a URL deletes its
/// keyword search term too.
#[test]
fn delete_url_deletes_keyword_search_term_visit() {
    let fx = Fixture::new();
    let mut url_info1 = fx.row("http://www.google.com/");
    url_info1.set_title(&utf16("Google"));
    url_info1.set_visit_count(4);
    url_info1.set_typed_count(2);
    url_info1.set_last_visit(fx.now() - TimeDelta::from_days(1));
    url_info1.set_hidden(false);
    let url_id = fx.add_url(&url_info1);
    assert_ne!(url_id, 0);

    // Add a keyword visit.
    assert!(fx.set_keyword_search_terms_for_url(url_id, kw(1), &utf16("visit")));

    // Delete the url.
    assert!(fx.delete_url_row(url_id));

    // Make sure the keyword visit was deleted.
    let mut enumerator = fx
        .create_keyword_search_term_visit_enumerator_with_prefix(kw(1), &utf16("visit"))
        .expect("enumerator");
    let matches = fx.autocomplete_terms(
        &mut enumerator,
        usize::MAX,
        SearchTermRankingPolicy::Recency,
    );
    assert_eq!(0, matches.len());
}

/// `EnumeratorForSignificant`: the URLs that are significant, most significant
/// first.
#[test]
fn enumerator_for_significant() {
    let fx = Fixture::new();
    let now = fx.now();
    // Add URLs which do and don't meet the criteria.
    assert_ne!(fx.add_url(&fx.row("http://www.url_no_match.com/")), 0);

    let mut url_match_visit_count2 = fx.row("http://www.url_match_visit_count.com/");
    url_match_visit_count2.set_visit_count(LOW_QUALITY_MATCH_VISIT_LIMIT);
    assert_ne!(fx.add_url(&url_match_visit_count2), 0);

    let mut url_match_typed_count2 = fx.row("http://www.url_match_typed_count.com/");
    url_match_typed_count2.set_typed_count(LOW_QUALITY_MATCH_TYPED_LIMIT);
    assert_ne!(fx.add_url(&url_match_typed_count2), 0);

    let mut url_match_last_visit2 = fx.row("http://www.url_match_last_visit2.com/");
    url_match_last_visit2.set_last_visit(now - TimeDelta::from_days(2));
    assert_ne!(fx.add_url(&url_match_last_visit2), 0);

    let mut url_match_typed_count1 = fx.row("http://www.url_match_higher_typed_count.com/");
    url_match_typed_count1.set_typed_count(LOW_QUALITY_MATCH_TYPED_LIMIT + 1);
    assert_ne!(fx.add_url(&url_match_typed_count1), 0);

    let mut url_match_visit_count1 = fx.row("http://www.url_match_higher_visit_count.com/");
    url_match_visit_count1.set_visit_count(LOW_QUALITY_MATCH_VISIT_LIMIT + 1);
    assert_ne!(fx.add_url(&url_match_visit_count1), 0);

    let mut url_match_last_visit1 = fx.row("http://www.url_match_last_visit.com/");
    url_match_last_visit1.set_last_visit(now - TimeDelta::from_days(1));
    assert_ne!(fx.add_url(&url_match_last_visit1), 0);

    let mut url_no_match_last_visit = fx.row("http://www.url_no_match_last_visit.com/");
    url_no_match_last_visit
        .set_last_visit(now - TimeDelta::from_days(LOW_QUALITY_MATCH_AGE_LIMIT_IN_DAYS + 1));
    assert_ne!(fx.add_url(&url_no_match_last_visit), 0);

    let mut url_hidden = fx.row("http://www.url_match_higher_typed_count.com/hidden");
    url_hidden.set_typed_count(LOW_QUALITY_MATCH_TYPED_LIMIT + 1);
    url_hidden.set_hidden(true);
    assert_ne!(fx.add_url(&url_hidden), 0);

    let mut history_enum = URLEnumerator::new();
    assert!(fx.init_url_enumerator_for_significant(&mut history_enum));

    // The URLs are in order of significance.
    let good_urls = [
        "http://www.url_match_higher_typed_count.com/",
        "http://www.url_match_typed_count.com/",
        "http://www.url_match_last_visit.com/",
        "http://www.url_match_last_visit2.com/",
        "http://www.url_match_higher_visit_count.com/",
        "http://www.url_match_visit_count.com/",
    ];
    let mut row = URLRow::default();
    let mut row_count = 0;
    while history_enum.get_next_url(fx.url_deps(), &mut row) {
        assert_eq!(
            good_urls
                .get(row_count)
                .copied()
                .unwrap_or_default()
                .as_bytes(),
            row.url().spec()
        );
        row_count += 1;
    }
    assert_eq!(6, row_count);
}

/// `EnumeratorForTypedOrSearched`: the typed and the searched URLs, hidden
/// ones included.
#[test]
fn enumerator_for_typed_or_searched() {
    let fx = Fixture::new();
    let mut typed = fx.row("http://www.typed.com/");
    typed.set_typed_count(1);
    let typed_id = fx.add_url(&typed);
    assert_ne!(typed_id, 0);

    let mut hidden_typed = fx.row("http://www.hidden-typed.com/");
    hidden_typed.set_typed_count(1);
    hidden_typed.set_hidden(true);
    let hidden_typed_id = fx.add_url(&hidden_typed);
    assert_ne!(hidden_typed_id, 0);

    let searched_id = fx.add_url(&fx.row("https://www.google.com/search?q=foo"));
    assert_ne!(searched_id, 0);
    assert!(fx.set_keyword_search_terms_for_url(searched_id, kw(1), &utf16("foo")));

    let mut visited = fx.row("http://www.visited.com/");
    visited.set_visit_count(10);
    assert_ne!(fx.add_url(&visited), 0);

    let mut enumerator = URLEnumerator::new();
    assert!(fx.init_url_enumerator_for_typed_or_searched(&mut enumerator));
    let mut ids = Vec::new();
    let mut row = URLRow::default();
    while enumerator.get_next_url(fx.url_deps(), &mut row) {
        ids.push(row.id());
    }
    ids.sort_unstable();
    let mut expected = vec![typed_id, hidden_typed_id, searched_id];
    expected.sort_unstable();
    assert_eq!(expected, ids);
}

/// `KeywordSearchTermRowEnumerator`: every row of the keyword search terms.
#[test]
fn keyword_search_term_row_enumerator() {
    let fx = Fixture::new();
    let foo_id = fx.add_url(&fx.row("https://www.google.com/search?q=Foo"));
    assert_ne!(foo_id, 0);
    assert!(fx.set_keyword_search_terms_for_url(foo_id, kw(1), &utf16("Foo")));

    let bar_id = fx.add_url(&fx.row("https://www.bing.com/search?q=Bar+Baz"));
    assert_ne!(bar_id, 0);
    assert!(fx.set_keyword_search_terms_for_url(bar_id, kw(2), &utf16("Bar  Baz")));

    let mut enumerator = fx
        .create_keyword_search_term_row_enumerator()
        .expect("enumerator");
    let mut rows = Vec::new();
    while let Some(row) = enumerator.get_next_row() {
        rows.push(*row);
    }
    rows.sort_by_key(|r| r.url_id);
    assert_eq!(2, rows.len());
    assert_search_term(&rows[0], kw(1), foo_id, "Foo", "foo");
    assert_search_term(&rows[1], kw(2), bar_id, "Bar  Baz", "bar baz");
}

/// `InsertKeywordSearchTermRow`: a row is stored as given.
#[test]
fn insert_keyword_search_term_row() {
    let fx = Fixture::new();
    let url_id = fx.add_url(&fx.row("https://www.google.com/search?q=Foo"));
    assert_ne!(url_id, 0);

    // The row is stored as given, without normalizing the term.
    let row = KeywordSearchTermRow {
        keyword_id: kw(1),
        url_id,
        term: utf16("Foo  Bar"),
        normalized_term: utf16("not normalized"),
    };
    assert!(fx.insert_keyword_search_term_row(&row));

    let mut stored = KeywordSearchTermRow::default();
    assert!(fx.get_keyword_search_term_row(url_id, Some(&mut stored)));
    assert_search_term(&stored, kw(1), url_id, "Foo  Bar", "not normalized");
}

/// `GetAndDeleteKeywordSearchTermByTerm`: rows by term, and deleting a term.
#[test]
fn get_and_delete_keyword_search_term_by_term() {
    let fx = Fixture::new();
    let now = fx.now();
    let mut url_info1 = fx.row("http://www.google.com/");
    url_info1.set_title(&utf16("Google"));
    url_info1.set_visit_count(4);
    url_info1.set_typed_count(2);
    url_info1.set_last_visit(now - TimeDelta::from_days(1));
    url_info1.set_hidden(false);
    let url_id1 = fx.add_url(&url_info1);
    assert_ne!(url_id1, 0);

    // Add a keyword visit.
    let keyword_id = kw(100);
    let keyword = utf16("visit");
    assert!(fx.set_keyword_search_terms_for_url(url_id1, keyword_id, &keyword));

    let mut url_info2 = fx.row("https://www.google.com/");
    url_info2.set_title(&utf16("Google"));
    url_info2.set_visit_count(4);
    url_info2.set_typed_count(2);
    url_info2.set_last_visit(now - TimeDelta::from_days(1));
    url_info2.set_hidden(false);
    let url_id2 = fx.add_url(&url_info2);
    assert_ne!(url_id2, 0);

    // Add the same keyword for url_info2.
    assert!(fx.set_keyword_search_terms_for_url(url_id2, keyword_id, &keyword));

    // Add another URL for different keyword.
    let mut url_info3 = fx.row("https://www.google.com/search");
    url_info3.set_title(&utf16("Google"));
    url_info3.set_visit_count(4);
    url_info3.set_typed_count(2);
    url_info3.set_last_visit(now - TimeDelta::from_days(1));
    url_info3.set_hidden(false);
    let url_id3 = fx.add_url(&url_info3);
    assert_ne!(url_id3, 0);
    let keyword2 = utf16("Search");
    assert!(fx.set_keyword_search_terms_for_url(url_id3, keyword_id, &keyword2));

    // We should get 2 rows for `keyword`.
    let mut rows = Vec::new();
    assert!(fx.get_keyword_search_term_rows(&keyword, &mut rows));
    assert_eq!(2, rows.len());
    if rows[0].url_id == url_id1 {
        assert_eq!(keyword, rows[0].term);
        assert_eq!(keyword, rows[1].term);
        assert_eq!(url_id2, rows[1].url_id);
    } else {
        assert_eq!(keyword, rows[0].term);
        assert_eq!(url_id1, rows[1].url_id);
        assert_eq!(keyword, rows[1].term);
        assert_eq!(url_id2, rows[0].url_id);
    }

    // We should get 1 row for `keyword2`.
    rows.clear();
    assert!(fx.get_keyword_search_term_rows(&keyword2, &mut rows));
    assert_eq!(1, rows.len());
    assert_eq!(keyword2, rows[0].term);
    assert_eq!(url_id3, rows[0].url_id);

    // Delete all rows have keyword.
    assert!(fx.delete_keyword_search_term(&keyword));
    rows.clear();

    // We should still find keyword2.
    assert!(fx.get_keyword_search_term_rows(&keyword2, &mut rows));
    assert_eq!(1, rows.len());
    assert_eq!(keyword2, rows[0].term);
    assert_eq!(url_id3, rows[0].url_id);
    rows.clear();

    // No row for keyword.
    assert!(fx.get_keyword_search_term_rows(&keyword, &mut rows));
    assert!(rows.is_empty());
}

/// `MigrationURLTableForAddingAUTOINCREMENT`: the version 33 table is moved to
/// the AUTOINCREMENT table, and the rowids are kept or not reused as SQLite does.
#[test]
fn migration_url_table_for_adding_autoincrement() {
    let fx = Fixture::new();
    fx.create_version_33_url_table();
    let now = fx.now();

    // First, add two URLs.
    let url1 = "http://www.google.com/";
    let mut url_info1 = fx.row(url1);
    url_info1.set_title(&utf16("Google"));
    url_info1.set_visit_count(4);
    url_info1.set_typed_count(2);
    url_info1.set_last_visit(now - TimeDelta::from_days(1));
    url_info1.set_hidden(false);
    let id1_initially = fx.add_url(&url_info1);
    assert_ne!(id1_initially, 0);

    let url2 = "http://mail.google.com/";
    let mut url_info2 = fx.row(url2);
    url_info2.set_title(&utf16("Google Mail"));
    url_info2.set_visit_count(3);
    url_info2.set_typed_count(0);
    url_info2.set_last_visit(now - TimeDelta::from_days(2));
    url_info2.set_hidden(true);
    assert_ne!(fx.add_url(&url_info2), 0);

    // Verify both are added.
    let info1 = fx.info_of(url1).expect("url 1");
    assert!(is_url_row_equal(&url_info1, &info1));
    let info2 = fx.info_of(url2).expect("url 2");
    assert!(is_url_row_equal(&url_info2, &info2));

    // Delete second URL, and add a new URL, verify id got re-used.
    assert!(fx.delete_url_row(info2.id()));
    let url3 = "http://maps.google.com/";
    let mut url_info3 = fx.row(url3);
    url_info3.set_title(&utf16("Google Maps"));
    url_info3.set_visit_count(7);
    url_info3.set_typed_count(6);
    url_info3.set_last_visit(now - TimeDelta::from_days(3));
    url_info3.set_hidden(false);
    assert_ne!(fx.add_url(&url_info3), 0);
    let info3 = fx.info_of(url3).expect("url 3");
    assert!(is_url_row_equal(&url_info3, &info3));

    // Verify the id re-used.
    assert_eq!(info2.id(), info3.id());

    // Upgrade urls table.
    fx.recreate_url_table_with_all_contents();

    // Verify all data kept.
    let info1 = fx.info_of(url1).expect("url 1 after upgrade");
    assert!(is_url_row_equal(&url_info1, &info1));
    assert!(fx.info_of(url2).is_none());
    let info3 = fx.info_of(url3).expect("url 3 after upgrade");
    assert!(is_url_row_equal(&url_info3, &info3));

    // Add a new URL.
    let url4 = "http://plus.google.com/";
    let mut url_info4 = fx.row(url4);
    url_info4.set_title(&utf16("Google Plus"));
    url_info4.set_visit_count(4);
    url_info4.set_typed_count(3);
    url_info4.set_last_visit(now - TimeDelta::from_days(4));
    url_info4.set_hidden(false);
    assert_ne!(fx.add_url(&url_info4), 0);

    // Verify The URL are added.
    let info4 = fx.info_of(url4).expect("url 4");
    assert!(is_url_row_equal(&url_info4, &info4));

    // Delete the newest URL, and add a new URL, verify id is not re-used.
    assert!(fx.delete_url_row(info4.id()));
    let url5 = "http://docs.google.com/";
    let mut url_info5 = fx.row(url5);
    url_info5.set_title(&utf16("Google Docs"));
    url_info5.set_visit_count(9);
    url_info5.set_typed_count(2);
    url_info5.set_last_visit(now - TimeDelta::from_days(5));
    url_info5.set_hidden(false);
    assert_ne!(fx.add_url(&url_info5), 0);
    let info5 = fx.info_of(url5).expect("url 5");
    assert!(is_url_row_equal(&url_info5, &info5));

    // Verify the id is not re-used.
    assert_ne!(info4.id(), info5.id());
}

/// `URLTableContainsAUTOINCREMENTTest`.
#[test]
fn url_table_contains_autoincrement() {
    let fx = Fixture::new();
    fx.create_version_33_url_table();
    assert!(!fx.url_table_contains_autoincrement());

    // Upgrade urls table.
    fx.recreate_url_table_with_all_contents();
    assert!(fx.url_table_contains_autoincrement());
}

/// `CreateTemporaryURLTableDropsExistingTable`: creating the temporary table
/// again empties it.
#[test]
fn create_temporary_url_table_drops_existing_table() {
    assert!(fx_create_temporary_table_is_ok());
}

fn fx_create_temporary_table_is_ok() -> bool {
    let fx = Fixture::new();
    if !fx.create_temporary_url_table() {
        return false;
    }
    let mut url_info = fx.row("http://www.google.com/");
    url_info.set_title(&utf16("Google"));
    url_info.set_visit_count(4);
    url_info.set_typed_count(2);
    url_info.set_last_visit(fx.now() - TimeDelta::from_days(1));
    url_info.set_hidden(false);
    if fx.add_temporary_url(&url_info) == 0 {
        return false;
    }
    if fx.count_of("SELECT COUNT(*) from temp_urls") != 1 {
        return false;
    }
    // Calling CreateTemporaryURLTable() should drop the existing table.
    fx.create_temporary_url_table();
    fx.count_of("SELECT COUNT(*) from temp_urls") == 0
}

/// `GetURLCountAndLastVisitForPrefix`.
#[test]
fn get_url_count_and_last_visit_for_prefix() {
    let fx = Fixture::new();
    let now = fx.now();
    let yesterday = now - TimeDelta::from_days(1);
    let last_week = now - TimeDelta::from_days(7);

    let mut row1 = fx.row("http://google.com/intl");
    row1.set_last_visit(yesterday);
    assert!(fx.add_url(&row1) != 0);

    let mut row2 = fx.row("http://google.com/us");
    row2.set_last_visit(last_week);
    assert!(fx.add_url(&row2) != 0);

    let mut row3 = fx.row("http://google.com/ny");
    row3.set_last_visit(now);
    assert!(fx.add_url(&row3) != 0);

    let mut row4 = fx.row("https://google.com/intl");
    row4.set_last_visit(yesterday);
    assert!(fx.add_url(&row4) != 0);

    let mut row5 = fx.row("http://google.com:8080/path");
    row5.set_last_visit(yesterday);
    assert!(fx.add_url(&row5) != 0);

    let mut row = URLCountAndLastVisitRow::default();
    assert!(fx.get_url_count_and_last_visit_for_prefix(b"http://google.com/", Some(&mut row)));
    assert_eq!(
        URLCountAndLastVisitRow {
            count: 3,
            last_visit_time: now
        },
        row
    );

    assert!(fx.get_url_count_and_last_visit_for_prefix(b"https://google.com/", Some(&mut row)));
    assert_eq!(
        URLCountAndLastVisitRow {
            count: 1,
            last_visit_time: yesterday
        },
        row
    );

    assert!(fx.get_url_count_and_last_visit_for_prefix(b"http://google.com:8080/", Some(&mut row)));
    assert_eq!(
        URLCountAndLastVisitRow {
            count: 1,
            last_visit_time: yesterday
        },
        row
    );

    assert!(fx.get_url_count_and_last_visit_for_prefix(b"http://example.com/", Some(&mut row)));
    assert_eq!(
        URLCountAndLastVisitRow {
            count: 0,
            last_visit_time: Time::default()
        },
        row
    );

    assert!(!fx.get_url_count_and_last_visit_for_prefix(b"", Some(&mut row)));
}

/// `GetURLRows_EmptyInput`: the output is cleared even for no IDs.
#[test]
fn get_url_rows_empty_input() {
    let fx = Fixture::new();
    let mut url_rows: BTreeMap<UrlId, URLRow> = BTreeMap::new();
    // Pre-populate to verify that GetURLRows clears the output container.
    url_rows.insert(42, fx.row("http://example.com/"));
    assert!(fx.get_url_rows(&[], &mut url_rows));
    assert!(url_rows.is_empty());
}

/// `GetURLRows_NonExistentAndCorrupt`: a corrupt row and missing IDs are
/// skipped.
#[test]
fn get_url_rows_non_existent_and_corrupt() {
    let fx = Fixture::new();
    let mut url_info1 = fx.row("http://www.google.com/");
    url_info1.set_title(&utf16("Google"));
    let id1 = fx.add_url(&url_info1);
    assert_ne!(id1, 0);

    // Directly insert a corrupted row with an invalid URL string into the
    // database. FillURLRow returns false for this row, so GetURLRows skips it.
    const CORRUPT_ID: UrlId = 54321;
    assert!(fx.get_db().execute(
        "INSERT INTO urls (id, url, title, visit_count, typed_count, \
         last_visit_time, hidden) VALUES (54321, 'not a valid url', 'Bad', 1, 0, \
         0, 0)"
    ));

    // Query with existing id1, corrupt id, and non-existent IDs (e.g. 99999, -1).
    let mut url_rows = BTreeMap::new();
    let query_ids = [id1, CORRUPT_ID, 99999, -1];
    assert!(fx.get_url_rows(&query_ids, &mut url_rows));
    assert_eq!(1, url_rows.len());
    let found = url_rows.get(&id1).expect("the row of id1");
    assert_eq!(url_info1.url().spec(), found.url().spec());
    assert_eq!(url_info1.title(), found.title());
}

/// `GetURLRows_DuplicateIDs`: a repeated ID gives one entry.
#[test]
fn get_url_rows_duplicate_ids() {
    let fx = Fixture::new();
    let mut url_info1 = fx.row("http://www.google.com/");
    url_info1.set_title(&utf16("Google"));
    let id1 = fx.add_url(&url_info1);
    assert_ne!(id1, 0);

    let mut url_info2 = fx.row("http://mail.google.com/");
    url_info2.set_title(&utf16("Google Mail"));
    let id2 = fx.add_url(&url_info2);
    assert_ne!(id2, 0);

    // Passing duplicate IDs in the query vector should not error or duplicate
    // map entries.
    let mut url_rows = BTreeMap::new();
    let query_ids = [id1, id2, id1, id2, id1];
    assert!(fx.get_url_rows(&query_ids, &mut url_rows));
    assert_eq!(2, url_rows.len());
    assert!(url_rows.contains_key(&id1));
    assert!(url_rows.contains_key(&id2));
}

/// `GetURLRows_BatchChunking`: the per-row lookups up to 12 IDs, and batches of
/// 250 IDs.
#[test]
fn get_url_rows_batch_chunking() {
    let fx = Fixture::new();
    // Insert 251 URLs to verify both the exact kBatchSize (250) boundary and the
    // second chunk boundary (kBatchSize + 1).
    const NUM_URLS: usize = 251;
    let mut expected_ids = Vec::with_capacity(NUM_URLS);
    for i in 0..NUM_URLS {
        let mut row = fx.row(&format!("http://example.com/{i}"));
        row.set_title(&utf16(&format!("Title {i}")));
        let id = fx.add_url(&row);
        assert_ne!(id, 0);
        expected_ids.push(id);
    }

    // Verify the per-row lookup threshold (12) and the first batched IN query
    // size (13).
    for count in [12usize, 13] {
        let mut url_rows = BTreeMap::new();
        assert!(fx.get_url_rows(&expected_ids[..count], &mut url_rows));
        assert_eq!(count, url_rows.len());
        for (i, id) in expected_ids[..count].iter().enumerate() {
            let row = url_rows.get(id).expect("a found row");
            assert_eq!(
                format!("http://example.com/{i}").as_bytes(),
                row.url().spec()
            );
            assert_eq!(utf16(&format!("Title {i}")), row.title());
        }
    }

    // Verify exact boundary of kBatchSize (250).
    let mut url_rows_250 = BTreeMap::new();
    assert!(fx.get_url_rows(&expected_ids[..250], &mut url_rows_250));
    assert_eq!(250, url_rows_250.len());

    // Verify boundary of kBatchSize + 1 (251).
    let mut url_rows_251 = BTreeMap::new();
    assert!(fx.get_url_rows(&expected_ids, &mut url_rows_251));
    assert_eq!(251, url_rows_251.len());
    for (i, id) in expected_ids.iter().enumerate() {
        let row = url_rows_251.get(id).expect("a found row");
        assert_eq!(
            format!("http://example.com/{i}").as_bytes(),
            row.url().spec()
        );
        assert_eq!(utf16(&format!("Title {i}")), row.title());
    }
}

/// `RecreateURLTableWithAllContents` with a failed copy: the error message goes
/// to the crash key, and the copy returns false. The C++ test does not cover
/// this path, so the test is written from the C++ code.
#[test]
fn recreate_url_table_sets_crash_key_when_copy_fails() {
    let fx = Fixture::new();
    // Without the urls table, the copy into the temporary table fails.
    assert!(fx.get_db().execute("DROP TABLE urls"));
    assert!(!fx.recreate_url_table_with_all_contents());
    assert!(RECREATE_URL_TABLE_DESCRIPTION.is_set());
    assert!(fx.get_db().get_error_message().is_some());
}
