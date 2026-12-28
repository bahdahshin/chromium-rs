// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/history/core/browser/visitsegment_database.{h,cc}.
//!
//! `VisitSegmentDatabase` tracks the pages that the most visited view uses.
//! In C++ it is a base class whose `GetDB()` is pure virtual. Here it is a
//! trait: an implementor provides the database and the state that the C++ keeps
//! in the class (`GetDB`, `histogram_recorded_`, the local time zone, the
//! feature flags, the clock and the histograms). The C++ calls to
//! `base::Time::LocalMidnight()`, `base::Time::Now()`, the global feature list
//! and the UMA macros go through those methods.
//!
//! The SQL is the same as in C++. `GetLastInsertRowId()` is `SELECT
//! last_insert_rowid()`, since [`DatabaseHost`] has no method for it.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time};
use components_history_s1::url_row::UrlId;
use components_history_s2::history_types::SegmentId;
use components_segmentation_platform_s5::history::core::browser::page_usage_data::PageUsageData;
use components_segmentation_platform_s5::history::core::browser::segment_scorer::{
    LocalTimeZone, SegmentScorer,
};
use sql_s1::sql_from_here;
use sql_s2::database::DatabaseHost;
use sql_s2::statement::Statement;
use sql_s2::transaction::Transaction;
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// `kEmptySegmentID`.
const EMPTY_SEGMENT_ID: SegmentId = 0;

/// `SegmentInfo`: the usage of one segment, one entry per day.
struct SegmentInfo {
    segment_id: SegmentId,
    time_slots: Vec<Time>,
    visit_counts: Vec<i32>,
}

/// `SegmentVisitor`: reads the `segment_usage` rows, which are ordered by
/// segment, and groups them by segment.
struct SegmentVisitor<'a> {
    statement: &'a mut Statement,
    /// The look-ahead segment ID of the next call to `step`. It is
    /// [`EMPTY_SEGMENT_ID`] at the end of the data.
    cur_segment_id: SegmentId,
}

impl<'a> SegmentVisitor<'a> {
    /// `statement` selects (segment_id, time_slot, visit_count) from
    /// segment_usage, ordered by segment_id.
    fn new(statement: &'a mut Statement) -> Self {
        let cur_segment_id = if statement.is_valid() && statement.step() {
            statement.column_int64(0)
        } else {
            EMPTY_SEGMENT_ID
        };
        Self {
            statement,
            cur_segment_id,
        }
    }

    /// `Step`: the next segment's entries, or `None` at the end of the data.
    fn step(&mut self) -> Option<SegmentInfo> {
        if self.cur_segment_id == EMPTY_SEGMENT_ID {
            return None;
        }
        let segment_id = self.cur_segment_id;
        let mut time_slots = Vec::new();
        let mut visit_counts = Vec::new();
        loop {
            time_slots.push(self.statement.column_time(1));
            visit_counts.push(self.statement.column_int(2));
            let next_segment_id = if self.statement.step() {
                self.statement.column_int64(0)
            } else {
                EMPTY_SEGMENT_ID
            };
            if next_segment_id != segment_id {
                self.cur_segment_id = next_segment_id;
                break;
            }
        }
        Some(SegmentInfo {
            segment_id,
            time_slots,
            visit_counts,
        })
    }
}

/// The state of [`VisitSegmentDatabase`] that the C++ keeps in the class.
#[derive(Debug, Default)]
pub struct VisitSegmentState {
    /// `histogram_recorded_`: whether the visual deduplication histogram has
    /// been recorded for this instance.
    histogram_recorded: Cell<bool>,
}

/// `ComputeSegmentName`: the segment name of a URL. It is the URL without the
/// query, the fragment, the port and the user information, with the common
/// host prefixes removed and https turned into http.
///
/// The name is not a URL. It is made from the canonical spec, which is ASCII,
/// so the name is always valid UTF-8.
pub fn compute_segment_name(url: &GURL) -> String {
    let host = url.host();
    // Strip various common prefixes in order to group the resulting hostnames
    // together and avoid duplicates.
    let mut r = Replacements::<u8>::default();
    for prefix in [
        b"www.".as_slice(),
        b"m.".as_slice(),
        b"mobile.".as_slice(),
        b"touch.".as_slice(),
    ] {
        let starts_with_prefix = host
            .get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix));
        if host.len() > prefix.len() && starts_with_prefix {
            if let Some(rest) = host.get(prefix.len()..) {
                r.set_host_str(rest);
            }
            break;
        }
    }

    // Remove other stuff we don't want.
    r.clear_username();
    r.clear_password();
    r.clear_query();
    r.clear_ref();
    r.clear_port();

    // Canonicalize https to http in order to avoid duplicates.
    if url.scheme_is(b"https") {
        r.set_scheme_str(b"http".as_slice());
    }

    let replaced = url.replace_components(&Url::default(), &r);
    String::from_utf8_lossy(replaced.spec()).into_owned()
}

/// The order of `QuerySegmentUsage`: a higher score comes first. Scores that are
/// within float epsilon of each other are ordered by the last visit, newest
/// first.
fn is_ranked_before(lhs: &PageUsageData, rhs: &PageUsageData) -> bool {
    // `kFloatEpsilon`, which C++ compares with the double scores.
    let epsilon = f64::from(f32::EPSILON);
    if lhs.get_score() - rhs.get_score() > epsilon {
        return true;
    }
    if rhs.get_score() - lhs.get_score() > epsilon {
        return false;
    }
    // Scores are considered close enough. Sort by descending last visit time.
    lhs.get_last_visit_timeslot() > rhs.get_last_visit_timeslot()
}

/// Stable merge sort by [`is_ranked_before`]. It never panics, even though
/// the comparison is not transitive when scores are close to each other.
/// `std::sort` in C++ is not stable either, so the order of ties may differ.
fn sort_by_rank(items: Vec<PageUsageData>) -> Vec<PageUsageData> {
    if items.len() <= 1 {
        return items;
    }
    let mut left = items;
    let right = left.split_off(left.len() / 2);
    merge_ranked(sort_by_rank(left), sort_by_rank(right))
}

/// Merges two lists that are sorted by [`is_ranked_before`].
fn merge_ranked(left: Vec<PageUsageData>, right: Vec<PageUsageData>) -> Vec<PageUsageData> {
    let mut out = Vec::with_capacity(left.len() + right.len());
    let mut left = left.into_iter();
    let mut right = right.into_iter();
    let mut next_left = left.next();
    let mut next_right = right.next();
    loop {
        let take_right = match (&next_left, &next_right) {
            (Some(l), Some(r)) => is_ranked_before(r, l),
            (Some(_), None) => false,
            (None, Some(_)) => true,
            (None, None) => break,
        };
        if take_right {
            if let Some(item) = next_right.take() {
                out.push(item);
            }
            next_right = right.next();
        } else {
            if let Some(item) = next_left.take() {
                out.push(item);
            }
            next_left = left.next();
        }
    }
    out
}

/// `RenameSegment`: sets the name of a segment.
fn rename_segment(db: &dyn DatabaseHost, segment_id: SegmentId, new_name: &str) -> bool {
    let mut statement = Statement::from_ref(db.get_cached_statement(
        sql_from_here!(),
        "UPDATE segments SET name = ? WHERE id = ?",
    ));
    statement.bind_string(0, new_name.as_bytes());
    statement.bind_int64(1, segment_id);
    statement.run()
}

/// `MergeSegments`: adds the usage of `from_segment_id` to `to_segment_id`,
/// moves the references to it, and deletes `from_segment_id`.
fn merge_segments<T: VisitSegmentDatabase + ?Sized>(
    this: &T,
    from_segment_id: SegmentId,
    to_segment_id: SegmentId,
) -> bool {
    let db = this.get_db();
    let mut transaction = Transaction::new(&db);
    if !transaction.begin() {
        return false;
    }

    // For each time slot where there are visits for the absorbed segment,
    // add them to the absorbing segment. The result of the update is not
    // checked, as in C++.
    {
        let mut select = Statement::from_ref(db.get_cached_statement(
            sql_from_here!(),
            "SELECT time_slot, visit_count FROM segment_usage WHERE segment_id = ?",
        ));
        select.bind_int64(0, from_segment_id);
        while select.step() {
            let ts = select.column_time(0);
            // `int amount` in C++: the 64-bit count is truncated.
            let visit_count = select.column_int64(1) as i32;
            this.update_segment_visit_count(to_segment_id, ts, visit_count);
        }
    }

    // Update all references in the visits database.
    let mut update = Statement::from_ref(db.get_cached_statement(
        sql_from_here!(),
        "UPDATE visits SET segment_id = ? WHERE segment_id = ?",
    ));
    update.bind_int64(0, to_segment_id);
    update.bind_int64(1, from_segment_id);
    if !update.run() {
        return false;
    }

    // Delete old segment usage data.
    let mut deletion1 = Statement::from_ref(db.get_cached_statement(
        sql_from_here!(),
        "DELETE FROM segment_usage WHERE segment_id = ?",
    ));
    deletion1.bind_int64(0, from_segment_id);
    if !deletion1.run() {
        return false;
    }

    // Delete old segment data.
    let mut deletion2 = Statement::from_ref(
        db.get_cached_statement(sql_from_here!(), "DELETE FROM segments WHERE id = ?"),
    );
    deletion2.bind_int64(0, from_segment_id);
    if !deletion2.run() {
        return false;
    }

    transaction.commit()
}

/// `GetLastInsertRowId`: `sqlite3_last_insert_rowid()` on the connection, read
/// with the SQL function of the same name.
fn last_insert_row_id(db: &dyn DatabaseHost) -> SegmentId {
    let mut statement = Statement::from_ref(db.get_unique_statement("SELECT last_insert_rowid()"));
    if statement.step() {
        statement.column_int64(0)
    } else {
        0
    }
}

/// `VisitSegmentDatabase`: the segments of the most visited view.
///
/// Call [`VisitSegmentDatabase::init_segment_tables`] before using the other
/// methods.
pub trait VisitSegmentDatabase {
    /// `GetDB()`: the database of the functions in this interface.
    fn get_db(&self) -> Rc<dyn DatabaseHost>;

    /// The state that the C++ keeps in the class.
    fn visit_segment_state(&self) -> &VisitSegmentState;

    /// The local time zone, which `base::Time::LocalMidnight()` uses.
    fn time_zone(&self) -> Rc<dyn LocalTimeZone>;

    /// The feature flags that `SegmentScorer::CreateFromFeatureFlags()` reads.
    fn features(&self) -> &FeatureList;

    /// The clock of `base::Time::Now()`.
    fn clock(&self) -> &dyn Clock;

    /// The histograms of the `UmaHistogram*` calls.
    fn histograms(&self) -> &Histograms;

    /// `InitSegmentTables`: creates the tables and indexes that are not there.
    /// Returns true on success.
    fn init_segment_tables(&self) -> bool {
        let db = self.get_db();
        // Segments table.
        if !db.does_table_exist("segments") {
            if !db.execute(
                "CREATE TABLE segments (id INTEGER PRIMARY KEY,name VARCHAR,url_id INTEGER NON NULL)",
            ) {
                return false;
            }
            if !db.execute("CREATE INDEX segments_name ON segments(name)") {
                return false;
            }
        }

        // This was added later, so it is created even if the table exists.
        if !db.execute("CREATE INDEX IF NOT EXISTS segments_url_id ON segments(url_id)") {
            return false;
        }

        // Segment usage table.
        if !db.does_table_exist("segment_usage") {
            if !db.execute(
                "CREATE TABLE segment_usage (id INTEGER PRIMARY KEY,segment_id INTEGER NOT NULL,time_slot INTEGER NOT NULL,visit_count INTEGER DEFAULT 0 NOT NULL)",
            ) {
                return false;
            }
            if !db.execute(
                "CREATE INDEX segment_usage_time_slot_segment_id ON segment_usage(time_slot, segment_id)",
            ) {
                return false;
            }
        }

        // Added in a later version, so this index is always tried.
        if !db.execute(
            "CREATE INDEX IF NOT EXISTS segments_usage_seg_id ON segment_usage(segment_id)",
        ) {
            return false;
        }

        true
    }

    /// `DropSegmentTables`. Dropping a table drops its indexes too.
    fn drop_segment_tables(&self) -> bool {
        let db = self.get_db();
        db.execute("DROP TABLE segments") && db.execute("DROP TABLE segment_usage")
    }

    /// `GetSegmentNamed`: the ID of the segment with `segment_name`, or 0.
    fn get_segment_named(&self, segment_name: &str) -> SegmentId {
        let db = self.get_db();
        let mut statement = Statement::from_ref(
            db.get_cached_statement(sql_from_here!(), "SELECT id FROM segments WHERE name = ?"),
        );
        statement.bind_string(0, segment_name.as_bytes());
        if statement.step() {
            statement.column_int64(0)
        } else {
            0
        }
    }

    /// `UpdateSegmentRepresentationURL`: makes `url_id` represent the segment.
    fn update_segment_representation_url(&self, segment_id: SegmentId, url_id: UrlId) -> bool {
        let db = self.get_db();
        let mut statement = Statement::from_ref(db.get_cached_statement(
            sql_from_here!(),
            "UPDATE segments SET url_id = ? WHERE id = ?",
        ));
        statement.bind_int64(0, url_id);
        statement.bind_int64(1, segment_id);
        statement.run()
    }

    /// `CreateSegment`: the ID of the new segment, or 0 on failure.
    fn create_segment(&self, url_id: UrlId, segment_name: &str) -> SegmentId {
        let db = self.get_db();
        let mut statement = Statement::from_ref(db.get_cached_statement(
            sql_from_here!(),
            "INSERT INTO segments (name, url_id) VALUES (?,?)",
        ));
        statement.bind_string(0, segment_name.as_bytes());
        statement.bind_int64(1, url_id);
        if statement.run() {
            last_insert_row_id(db.as_ref())
        } else {
            0
        }
    }

    /// `UpdateSegmentVisitCount`: adds `amount` visits to the day of `ts`. The
    /// day is the local day. A new day is only made for a positive amount.
    fn update_segment_visit_count(&self, segment_id: SegmentId, ts: Time, amount: i32) -> bool {
        let db = self.get_db();
        let t = self.time_zone().local_midnight(ts);

        let mut select = Statement::from_ref(db.get_cached_statement(
            sql_from_here!(),
            "SELECT id, visit_count FROM segment_usage WHERE time_slot = ? AND segment_id = ?",
        ));
        select.bind_time(0, t);
        select.bind_int64(1, segment_id);

        if !select.is_valid() {
            return false;
        }

        if select.step() {
            let mut update = Statement::from_ref(db.get_cached_statement(
                sql_from_here!(),
                "UPDATE segment_usage SET visit_count = ? WHERE id = ?",
            ));
            update.bind_int64(0, select.column_int64(1).wrapping_add(i64::from(amount)));
            update.bind_int64(1, select.column_int64(0));
            update.run()
        } else if amount > 0 {
            let mut insert = Statement::from_ref(db.get_cached_statement(
                sql_from_here!(),
                "INSERT INTO segment_usage (segment_id, time_slot, visit_count) VALUES (?, ?, ?)",
            ));
            insert.bind_int64(0, segment_id);
            insert.bind_time(1, t);
            insert.bind_int64(2, i64::from(amount));
            insert.run()
        } else {
            true
        }
    }

    /// `QuerySegmentUsage`: the highest-ranked segments, up to
    /// `max_result_count`. If `url_filter` is given, only URLs for which it
    /// returns true are included.
    ///
    /// The scores come from the scorer named `recency_factor_name`, or from the
    /// feature flags if it is `None`. `recency_window_days` limits the days
    /// that are scored.
    fn query_segment_usage(
        &self,
        max_result_count: i32,
        url_filter: Option<&dyn Fn(&GURL) -> bool>,
        recency_factor_name: Option<&str>,
        recency_window_days: Option<usize>,
    ) -> Vec<PageUsageData> {
        let db = self.get_db();

        // Phase 1: Gather all segments and compute scores.
        let now = self.clock().now();
        let mut statement = Statement::from_ref(db.get_cached_statement(
            sql_from_here!(),
            "SELECT segment_id, time_slot, visit_count FROM segment_usage ORDER BY segment_id",
        ));
        if !statement.is_valid() {
            return Vec::new();
        }

        let time_zone = self.time_zone();
        let scorer = match recency_factor_name {
            Some(name) => SegmentScorer::create(name, self.features(), time_zone),
            None => SegmentScorer::create_from_feature_flags(self.features(), time_zone),
        };
        let mut segments = Vec::new();
        let mut visitor = SegmentVisitor::new(&mut statement);
        while let Some(segment_info) = visitor.step() {
            debug_assert!(!segment_info.time_slots.is_empty());
            debug_assert_eq!(
                segment_info.time_slots.len(),
                segment_info.visit_counts.len()
            );

            let mut segment = PageUsageData::new(segment_info.segment_id);
            segment.set_last_visit_timeslot(
                segment_info
                    .time_slots
                    .iter()
                    .copied()
                    .max()
                    .unwrap_or_default(),
            );
            // The sum is an `i32`, and it wraps on overflow.
            segment.set_visit_count(
                segment_info
                    .visit_counts
                    .iter()
                    .fold(0_i32, |sum, &count| sum.wrapping_add(count)),
            );
            segment.set_score(f64::from(scorer.compute(
                &segment_info.time_slots,
                &segment_info.visit_counts,
                now,
                recency_window_days,
            )));
            segments.push(segment);
        }
        let segments = sort_by_rank(segments);

        // Phase 2: Read details (url, title, etc.) for the highest-ranked
        // segments. Deduplicate along the way.
        let mut statement2 = Statement::from_ref(db.get_cached_statement(
            sql_from_here!(),
            "SELECT urls.url, urls.title FROM urls JOIN segments ON segments.url_id = urls.id WHERE segments.id = ?",
        ));
        if !statement2.is_valid() {
            return Vec::new();
        }

        // The length for title truncation in the deduplication. Tile titles
        // are truncated, so a difference after this length is not visible.
        const TITLE_DEDUP_LENGTH: usize = 10;

        debug_assert!(max_result_count >= 0);
        let mut results = Vec::new();
        // (hostname, title) pairs that were already added.
        let mut added_host_titles: BTreeSet<(Vec<u8>, Vec<u16>)> = BTreeSet::new();
        // The number of duplicate tiles.
        let mut duplicate_tiles: i32 = 0;
        for mut pud in segments {
            statement2.bind_int64(0, pud.get_id());
            if statement2.step() {
                let url = GURL::from_bytes(&Url::default(), &statement2.column_string_view(0));
                if url_filter.is_none_or(|filter| filter(&url)) {
                    let title = statement2.column_string16(1);
                    let title_prefix: Vec<u16> =
                        title.iter().take(TITLE_DEDUP_LENGTH).copied().collect();
                    if added_host_titles.insert((url.get_host(), title_prefix)) {
                        pud.set_url(url);
                        pud.set_title(title);
                        results.push(pud);
                        // `static_cast<size_t>(max_result_count)`: a negative
                        // count becomes a very large one, as in C++.
                        if results.len() >= max_result_count as usize {
                            break;
                        }
                    } else {
                        duplicate_tiles += 1;
                    }
                }
            }
            statement2.reset(true);
        }

        if !self.visit_segment_state().histogram_recorded.get() {
            self.histograms().record(
                "History.MostVisitedTilesVisualDeduplication",
                i64::from(duplicate_tiles),
            );
            self.visit_segment_state().histogram_recorded.set(true);
        }
        results
    }

    /// `DeleteSegmentDataOlderThan`: deletes the usage of the days before the
    /// local day of `older_than`.
    fn delete_segment_data_older_than(&self, older_than: Time) -> bool {
        let db = self.get_db();
        let mut statement = Statement::from_ref(db.get_cached_statement(
            sql_from_here!(),
            "DELETE FROM segment_usage WHERE time_slot < ?",
        ));
        statement.bind_time(0, self.time_zone().local_midnight(older_than));
        statement.run()
    }

    /// `DeleteSegmentForURL`: deletes the segment that uses `url_id`, with its
    /// usage.
    fn delete_segment_for_url(&self, url_id: UrlId) -> bool {
        let db = self.get_db();
        let mut delete_usage = Statement::from_ref(db.get_cached_statement(
            sql_from_here!(),
            "DELETE FROM segment_usage WHERE segment_id IN (SELECT id FROM segments WHERE url_id = ?)",
        ));
        delete_usage.bind_int64(0, url_id);
        if !delete_usage.run() {
            return false;
        }

        let mut delete_seg = Statement::from_ref(
            db.get_cached_statement(sql_from_here!(), "DELETE FROM segments WHERE url_id = ?"),
        );
        delete_seg.bind_int64(0, url_id);
        delete_seg.run()
    }

    /// `MigratePresentationIndex`: removes the `pres_index` column from the
    /// segments table, and the presentation table.
    fn migrate_presentation_index(&self) -> bool {
        let db = self.get_db();
        let mut transaction = Transaction::new(&db);
        transaction.begin()
            && db.execute("DROP TABLE presentation")
            && db.execute(
                "CREATE TABLE segments_tmp (id INTEGER PRIMARY KEY,name VARCHAR,url_id INTEGER NON NULL)",
            )
            && db.execute("INSERT INTO segments_tmp SELECT id, name, url_id FROM segments")
            && db.execute("DROP TABLE segments")
            && db.execute("ALTER TABLE segments_tmp RENAME TO segments")
            && transaction.commit()
    }

    /// `MigrateVisitSegmentNames`: recomputes the name of each segment. Where
    /// two segments get the same name, they are merged.
    fn migrate_visit_segment_names(&self) -> bool {
        let db = self.get_db();
        let mut select =
            Statement::from_ref(db.get_unique_statement("SELECT id, name FROM segments"));
        if !select.is_valid() {
            return false;
        }

        let mut success = true;
        while select.step() {
            let id = select.column_int64(0);
            let old_name = select.column_string_view(1);
            let new_name = compute_segment_name(&GURL::from_bytes(&Url::default(), &old_name));
            if new_name.is_empty() || old_name == new_name.as_bytes() {
                continue;
            }

            let to_segment_id = self.get_segment_named(&new_name);
            if to_segment_id != 0 {
                // `new_name` is already in use, so merge.
                success = success && merge_segments(self, id, to_segment_id);
            } else {
                // Trivial rename of the segment.
                success = success && rename_segment(db.as_ref(), id, &new_name);
            }
        }
        success
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name_of(spec: &str) -> String {
        let url = url_parse_s1::gurl(spec);
        compute_segment_name(&url)
    }

    #[test]
    fn segment_name_strips_query_fragment_and_port() {
        assert_eq!(
            name_of("https://example.com:8443/path?q=1#frag"),
            "http://example.com/path"
        );
    }

    #[test]
    fn segment_name_strips_common_host_prefixes() {
        assert_eq!(name_of("https://www.example.com/"), "http://example.com/");
        assert_eq!(name_of("http://m.example.com/a"), "http://example.com/a");
        assert_eq!(
            name_of("http://mobile.example.com/a"),
            "http://example.com/a"
        );
        assert_eq!(
            name_of("http://touch.example.com/a"),
            "http://example.com/a"
        );
    }

    #[test]
    fn segment_name_keeps_hosts_that_only_start_like_a_prefix() {
        assert_eq!(
            name_of("http://mail.example.com/"),
            "http://mail.example.com/"
        );
        assert_eq!(name_of("http://WWW.example.com/"), "http://example.com/");
    }

    #[test]
    fn segment_name_keeps_http_scheme() {
        assert_eq!(name_of("http://example.com/x"), "http://example.com/x");
    }

    #[test]
    fn segment_name_of_user_and_password_is_removed() {
        assert_eq!(
            name_of("https://user:pass@example.com/x"),
            "http://example.com/x"
        );
    }

    #[test]
    fn ranking_prefers_higher_score_and_breaks_close_ties_by_recency() {
        let mut low = PageUsageData::new(1);
        low.set_score(1.0);
        let mut high = PageUsageData::new(2);
        high.set_score(2.0);
        assert!(is_ranked_before(&high, &low));
        assert!(!is_ranked_before(&low, &high));

        let mut older = PageUsageData::new(3);
        older.set_score(2.0);
        older.set_last_visit_timeslot(Time::from_time_t(100));
        let mut newer = PageUsageData::new(4);
        newer.set_score(2.0);
        newer.set_last_visit_timeslot(Time::from_time_t(200));
        assert!(is_ranked_before(&newer, &older));
        assert!(!is_ranked_before(&older, &newer));
    }

    #[test]
    fn sort_by_rank_orders_segments() {
        let make = |id: SegmentId, score: f64| {
            let mut segment = PageUsageData::new(id);
            segment.set_score(score);
            segment
        };
        let sorted = sort_by_rank(vec![make(1, 1.0), make(2, 3.0), make(3, 2.0)]);
        let ids: Vec<SegmentId> = sorted.iter().map(|s| s.get_id()).collect();
        assert_eq!(ids, vec![2, 3, 1]);
    }
}
