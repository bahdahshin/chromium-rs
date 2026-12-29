// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/url_row.{h,cc}`.
//!
//! `URLResult` derives from `URLRow` in C++. Here it holds a `URLRow` and
//! dereferences to it, so the row's methods work on a result too.

use std::ops::{Deref, DerefMut};

use chromium_base::strings::string_to_int;
use chromium_base::time::Time;
use query_parser::{MatchPosition, Snippet};
use url_s2::gurl::GURL;

/// `history::URLID`.
pub type UrlId = i64;

/// `history::VisitID`: corresponds to the "id" column of the "visits" table.
pub type VisitId = i64;

/// `kInvalidVisitID`. SQL AUTOINCREMENT's first row has id 1, so 0 is a
/// null-like sentinel.
pub const INVALID_VISIT_ID: VisitId = 0;

/// `history::URLRow`: all information globally associated with one URL.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct URLRow {
    id: UrlId,
    url: GURL,
    title: Vec<u16>,
    visit_count: i32,
    typed_count: i32,
    last_visit: Time,
    hidden: bool,
}

/// `URLRows`.
pub type URLRows = Vec<URLRow>;

impl URLRow {
    /// `URLRow()`: an empty row with id 0.
    pub fn new() -> Self {
        Self::default()
    }

    /// `URLRow(const GURL& url)`.
    pub fn from_url(url: GURL) -> Self {
        Self {
            url,
            ..Self::default()
        }
    }

    /// `URLRow(const GURL& url, URLID id)`. Used when the id comes with the
    /// URL, for example in an IPC message.
    pub fn from_url_and_id(url: GURL, id: UrlId) -> Self {
        Self {
            id,
            url,
            ..Self::default()
        }
    }

    pub fn id(&self) -> UrlId {
        self.id
    }

    /// `set_id`. Set only when the row came from the database by a key other
    /// than its id, and the id is not yet set.
    pub fn set_id(&mut self, id: UrlId) {
        self.id = id;
    }

    pub fn set_url(&mut self, url: GURL) {
        self.url = url;
    }

    pub fn url(&self) -> &GURL {
        &self.url
    }

    pub fn title(&self) -> &[u16] {
        &self.title
    }

    pub fn set_title(&mut self, title: &[u16]) {
        if title != self.title.as_slice() {
            self.title = title.to_vec();
        }
    }

    /// The number of times this URL has been visited.
    pub fn visit_count(&self) -> i32 {
        self.visit_count
    }

    pub fn set_visit_count(&mut self, visit_count: i32) {
        self.visit_count = visit_count;
    }

    /// The number of times the URL was typed in the Omnibox.
    pub fn typed_count(&self) -> i32 {
        self.typed_count
    }

    pub fn set_typed_count(&mut self, typed_count: i32) {
        self.typed_count = typed_count;
    }

    pub fn last_visit(&self) -> Time {
        self.last_visit
    }

    pub fn set_last_visit(&mut self, last_visit: Time) {
        self.last_visit = last_visit;
    }

    /// If this is set, the URL is not autocompleted.
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    pub fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
    }

    /// `EstimateMemoryUsage()`. Counts the URL's spec and the title's buffer as
    /// the memory estimator does for a string that is not short: the capacity
    /// plus one, in bytes. Rust has no short string optimization, so a title is
    /// always counted as a heap buffer.
    pub fn estimate_memory_usage(&self) -> usize {
        self.url.estimate_memory_usage() + (self.title.capacity() + 1) * std::mem::size_of::<u16>()
    }

    /// `Swap`: exchanges the contents of two rows.
    pub fn swap(&mut self, other: &mut URLRow) {
        std::mem::swap(self, other);
    }
}

/// `URLRow::URLRowHasURL`: a predicate that tells whether a row has a URL.
#[derive(Clone, Copy, Debug)]
pub struct URLRowHasURL<'a> {
    url: &'a GURL,
}

impl<'a> URLRowHasURL<'a> {
    pub fn new(url: &'a GURL) -> Self {
        Self { url }
    }

    /// `operator()`.
    pub fn call(&self, row: &URLRow) -> bool {
        row.url() == self.url
    }
}

// Annotations -----------------------------------------------------------------

/// `VisitContentAnnotationFlag::kNone`.
pub const VISIT_CONTENT_ANNOTATION_FLAG_NONE: u64 = 0;
/// `VisitContentAnnotationFlag::kDeprecatedFlocEligibleRelaxed`. Only referenced
/// by a database migration test.
pub const VISIT_CONTENT_ANNOTATION_FLAG_DEPRECATED_FLOC_ELIGIBLE_RELAXED: u64 = 1 << 0;
/// `VisitContentAnnotationFlag::kDeprecatedBrowsingTopicsEligible`.
pub const VISIT_CONTENT_ANNOTATION_FLAG_DEPRECATED_BROWSING_TOPICS_ELIGIBLE: u64 = 1 << 1;

/// `VisitContentAnnotationFlags`.
pub type VisitContentAnnotationFlags = u64;

/// `VisitContentModelAnnotations`: annotations computed by ML models.
#[derive(Clone, Debug, PartialEq)]
pub struct VisitContentModelAnnotations {
    /// A value from 0 to 1 for how visible the page might be. Negative means
    /// the default, which is no score.
    pub visibility_score: f32,
    /// Category IDs and weights, with no duplicate IDs.
    pub categories: Vec<Category>,
    /// The version of the page topics model used to annotate content.
    pub page_topics_model_version: i64,
    /// Entity IDs and weights, with no duplicate IDs.
    pub entities: Vec<Category>,
}

/// `VisitContentModelAnnotations::kDefaultVisibilityScore`.
pub const DEFAULT_VISIBILITY_SCORE: f32 = -1.0;
/// `VisitContentModelAnnotations::kDefaultPageTopicsModelVersion`.
pub const DEFAULT_PAGE_TOPICS_MODEL_VERSION: i64 = -1;

impl Default for VisitContentModelAnnotations {
    fn default() -> Self {
        Self {
            visibility_score: DEFAULT_VISIBILITY_SCORE,
            categories: Vec::new(),
            page_topics_model_version: DEFAULT_PAGE_TOPICS_MODEL_VERSION,
            entities: Vec::new(),
        }
    }
}

/// `VisitContentModelAnnotations::Category`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Category {
    pub id: String,
    pub weight: i32,
}

impl Category {
    /// `Category(const std::string& id, int weight)`.
    pub fn new(id: &str, weight: i32) -> Self {
        Self {
            id: id.to_owned(),
            weight,
        }
    }

    /// `Category::FromStringViewVector`. The input is an ID and an integer
    /// weight. Returns `None` unless there are exactly two entries and the
    /// weight parses.
    pub fn from_string_view_vector(vector: &[&str]) -> Option<Self> {
        let [id, weight] = vector else {
            return None;
        };
        let weight = string_to_int::<i32>(weight)?;
        Some(Self {
            id: (*id).to_owned(),
            weight,
        })
    }

    /// `Category::ToString`: "id:weight".
    pub fn to_string_form(&self) -> String {
        format!("{}:{}", self.id, self.weight)
    }
}

impl VisitContentModelAnnotations {
    /// The constructor with all four fields.
    pub fn new(
        visibility_score: f32,
        categories: &[Category],
        page_topics_model_version: i64,
        entities: &[Category],
    ) -> Self {
        Self {
            visibility_score,
            categories: categories.to_vec(),
            page_topics_model_version,
            entities: entities.to_vec(),
        }
    }

    /// `MergeCategoryIntoVector`. Upgrades the weight of a category that is
    /// already there, and appends it if it is not.
    pub fn merge_category_into_vector(category: &Category, categories: &mut Vec<Category>) {
        for this_category in categories.iter_mut() {
            if category.id == this_category.id {
                this_category.weight = this_category.weight.max(category.weight);
                return;
            }
        }
        categories.push(category.clone());
    }

    /// `MergeFrom`: merges the scores, categories and entities of a duplicate
    /// visit.
    pub fn merge_from(&mut self, other: &VisitContentModelAnnotations) {
        // Keep the lesser of the two visibility scores, but ignore the negative
        // sentinel values.
        if (self.visibility_score < 0.0 && other.visibility_score >= 0.0)
            || (self.visibility_score >= 0.0
                && other.visibility_score >= 0.0
                && other.visibility_score < self.visibility_score)
        {
            self.visibility_score = other.visibility_score;
        }
        for other_category in &other.categories {
            Self::merge_category_into_vector(other_category, &mut self.categories);
        }
        for other_entity in &other.entities {
            Self::merge_category_into_vector(other_entity, &mut self.entities);
        }
    }
}

/// `VisitContentAnnotations`: annotations made to page content for a visit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VisitContentAnnotations {
    pub annotation_flags: VisitContentAnnotationFlags,
    pub model_annotations: VisitContentModelAnnotations,
    /// Related searches for a Google SRP visit.
    pub related_searches: Vec<String>,
    pub search_normalized_url: GURL,
    pub search_terms: Vec<u16>,
    /// Alternative page title for the visit.
    pub alternative_title: String,
    /// Language of the page as an ISO 639 code. May be "und".
    pub page_language: String,
    pub password_state: PasswordState,
    /// Whether there is a URL-keyed image for this visit.
    pub has_url_keyed_image: bool,
}

/// `VisitContentAnnotations::PasswordState`. The values are persisted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PasswordState {
    #[default]
    Unknown = 0,
    NoPasswordField = 1,
    HasPasswordField = 2,
}

impl VisitContentAnnotations {
    /// The constructor with every field. `PasswordState` and the flags are
    /// passed in, as in C++.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        annotation_flags: VisitContentAnnotationFlags,
        model_annotations: VisitContentModelAnnotations,
        related_searches: &[String],
        search_normalized_url: GURL,
        search_terms: &[u16],
        alternative_title: &str,
        page_language: &str,
        password_state: PasswordState,
        has_url_keyed_image: bool,
    ) -> Self {
        Self {
            annotation_flags,
            model_annotations,
            related_searches: related_searches.to_vec(),
            search_normalized_url,
            search_terms: search_terms.to_vec(),
            alternative_title: alternative_title.to_owned(),
            page_language: page_language.to_owned(),
            password_state,
            has_url_keyed_image,
        }
    }
}

/// `URLResult`: a URL row with a visit and its match information.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct URLResult {
    row: URLRow,
    visit_id: VisitId,
    visit_time: Time,
    content_annotations: VisitContentAnnotations,
    snippet: Snippet,
    title_match_positions: Vec<MatchPosition>,
    blocked_visit: bool,
    actor_source: bool,
    app_id: Option<String>,
}

impl Deref for URLResult {
    type Target = URLRow;

    fn deref(&self) -> &URLRow {
        &self.row
    }
}

impl DerefMut for URLResult {
    fn deref_mut(&mut self) -> &mut URLRow {
        &mut self.row
    }
}

impl From<URLRow> for URLResult {
    /// `URLResult(const URLRow& url_row)`.
    fn from(row: URLRow) -> Self {
        Self {
            row,
            ..Self::default()
        }
    }
}

impl URLResult {
    /// `URLResult(const GURL& url, base::Time visit_time)`.
    pub fn new(url: GURL, visit_time: Time) -> Self {
        Self {
            row: URLRow::from_url(url),
            visit_time,
            ..Self::default()
        }
    }

    pub fn visit_id(&self) -> VisitId {
        self.visit_id
    }

    pub fn set_visit_id(&mut self, visit_id: VisitId) {
        self.visit_id = visit_id;
    }

    pub fn visit_time(&self) -> Time {
        self.visit_time
    }

    pub fn set_visit_time(&mut self, visit_time: Time) {
        self.visit_time = visit_time;
    }

    pub fn content_annotations(&self) -> &VisitContentAnnotations {
        &self.content_annotations
    }

    pub fn set_content_annotations(&mut self, content_annotations: VisitContentAnnotations) {
        self.content_annotations = content_annotations;
    }

    pub fn snippet(&self) -> &Snippet {
        &self.snippet
    }

    pub fn blocked_visit(&self) -> bool {
        self.blocked_visit
    }

    pub fn set_blocked_visit(&mut self, blocked_visit: bool) {
        self.blocked_visit = blocked_visit;
    }

    pub fn has_actor_source(&self) -> bool {
        self.actor_source
    }

    pub fn set_actor_source(&mut self, actor_source: bool) {
        self.actor_source = actor_source;
    }

    pub fn app_id(&self) -> Option<String> {
        self.app_id.clone()
    }

    pub fn set_app_id(&mut self, app_id: Option<String>) {
        self.app_id = app_id;
    }

    /// For a title match, one entry per word of the title that matched a query
    /// term, with the start and end of the match.
    pub fn title_match_positions(&self) -> &[MatchPosition] {
        &self.title_match_positions
    }

    /// `CompareVisitTime`: true when `lhs` is visited later than `rhs`. Used
    /// to sort newest first.
    pub fn compare_visit_time(lhs: &URLResult, rhs: &URLResult) -> bool {
        lhs.visit_time() > rhs.visit_time()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn category(id: &str, weight: i32) -> Category {
        Category::new(id, weight)
    }

    #[test]
    fn merge_category_into_vector() {
        let mut categories = vec![category("category1", 40), category("category2", 20)];
        VisitContentModelAnnotations::merge_category_into_vector(
            &category("category1", 50),
            &mut categories,
        );
        assert_eq!(
            categories,
            vec![category("category1", 50), category("category2", 20)]
        );
        VisitContentModelAnnotations::merge_category_into_vector(
            &category("category3", 30),
            &mut categories,
        );
        assert_eq!(
            categories,
            vec![
                category("category1", 50),
                category("category2", 20),
                category("category3", 30)
            ]
        );
    }

    #[test]
    fn merge_visibility_scores() {
        struct TestCase {
            label: &'static str,
            starting_score: f32,
            merge_score: f32,
            want_score: f32,
        }
        let tests = [
            TestCase {
                label: "Default score is overwritten",
                starting_score: -1.0,
                merge_score: 0.5,
                want_score: 0.5,
            },
            TestCase {
                label: "Default score is overwritten with 0",
                starting_score: -1.0,
                merge_score: 0.0,
                want_score: 0.0,
            },
            TestCase {
                label: "Set score is not overwritten",
                starting_score: 0.5,
                merge_score: -1.0,
                want_score: 0.5,
            },
            TestCase {
                label: "Set score of 0 is not overwritten",
                starting_score: 0.0,
                merge_score: -1.0,
                want_score: 0.0,
            },
            TestCase {
                label: "Takes the lowest of two set scores, merge is lower",
                starting_score: 0.5,
                merge_score: 0.0,
                want_score: 0.0,
            },
            TestCase {
                label: "Takes the lowest of two set scores, starting is lower",
                starting_score: 0.0,
                merge_score: 0.5,
                want_score: 0.0,
            },
            TestCase {
                label: "Both default values is ignored",
                starting_score: -1.0,
                merge_score: -1.0,
                want_score: -1.0,
            },
        ];
        for test in &tests {
            let mut starting = VisitContentModelAnnotations {
                visibility_score: test.starting_score,
                ..VisitContentModelAnnotations::default()
            };
            let merge_me = VisitContentModelAnnotations {
                visibility_score: test.merge_score,
                ..VisitContentModelAnnotations::default()
            };
            starting.merge_from(&merge_me);
            assert!(
                (starting.visibility_score - test.want_score).abs() < 0.001,
                "{}",
                test.label
            );
        }
    }

    #[test]
    fn visit_content_annotations_are_moved_whole() {
        // The C++ test checks that a moved-from object is empty. A Rust move
        // consumes the value, so only the contents of the moved-to value are
        // checked here.
        let mut original = VisitContentAnnotations::default();
        original
            .model_annotations
            .categories
            .push(category("cat1", 10));
        original
            .model_annotations
            .entities
            .push(category("ent1", 20));
        original.related_searches = vec!["search1".to_owned(), "search2".to_owned()];
        original.search_terms = "test search".encode_utf16().collect();
        original.alternative_title = "alt title".to_owned();
        original.page_language = "en".to_owned();

        let moved_constructed = original;
        assert_eq!(1, moved_constructed.model_annotations.categories.len());
        assert_eq!("cat1", moved_constructed.model_annotations.categories[0].id);
        assert_eq!(1, moved_constructed.model_annotations.entities.len());
        assert_eq!(2, moved_constructed.related_searches.len());
        assert_eq!(
            "test search".encode_utf16().collect::<Vec<u16>>(),
            moved_constructed.search_terms
        );
        assert_eq!("alt title", moved_constructed.alternative_title);
        assert_eq!("en", moved_constructed.page_language);

        let moved_assigned = moved_constructed;
        assert_eq!(1, moved_assigned.model_annotations.categories.len());
        assert_eq!(2, moved_assigned.related_searches.len());
        assert_eq!("alt title", moved_assigned.alternative_title);
    }

    #[test]
    fn url_result_set_content_annotations_move() {
        let mut result = URLResult::default();
        let annotations = VisitContentAnnotations {
            related_searches: vec!["query1".to_owned(), "query2".to_owned()],
            alternative_title: "my page".to_owned(),
            ..VisitContentAnnotations::default()
        };
        // The C++ test also checks that the moved-from value is empty, which
        // a Rust move makes impossible to observe.
        result.set_content_annotations(annotations);
        assert_eq!(2, result.content_annotations().related_searches.len());
        assert_eq!("query1", result.content_annotations().related_searches[0]);
        assert_eq!("my page", result.content_annotations().alternative_title);
    }

    #[test]
    fn category_from_string_view_vector() {
        assert_eq!(
            Some(category("a", 7)),
            Category::from_string_view_vector(&["a", "7"])
        );
        assert_eq!(None, Category::from_string_view_vector(&["a"]));
        assert_eq!(None, Category::from_string_view_vector(&["a", "x"]));
        assert_eq!(
            "a:7",
            Category::from_string_view_vector(&["a", "7"])
                .map(|c| c.to_string_form())
                .unwrap_or_default()
        );
    }
}
