//! Port of `components/history_clusters/core/history_clusters_util.{h,cc}`.
//!
//! The C++ reads the global config with `GetConfig()`. Here the config is a
//! parameter of every function that needs it, so the caller passes the value
//! that `GetConfig()` would have returned.
//!
//! Not ported here: `ComputeURLForDeduping` and `ComputeURLForDisplay`, which
//! need a `FormatterEnv` and `UrlFunctions` implementation that this crate does
//! not depend on, and `IsTransitionUserVisible`, which needs `ui-base-s1`. See
//! `lib.rs`.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use components_history_s2::history_types::{Cluster, ClusterVisit, InteractionState, LabelSource};
use components_language_detection_s1::config::Config;
use components_user_education_s2::history_clusters_types::ClusteringRequestSource;
use query_parser::{
    does_query_match_text, does_query_match_words, extract_query_words, parse_query_nodes,
    MatchingAlgorithm, QueryNode,
};
use url_s2::gurl::GURL;

/// `base::i18n::ToLower` for UTF-16 text. Runs of valid text use Rust's
/// Unicode lowercase mapping, and unpaired surrogates are copied unchanged.
fn to_lower(text: &[u16]) -> Vec<u16> {
    fn flush(run: &mut String, out: &mut Vec<u16>) {
        if !run.is_empty() {
            out.extend(run.to_lowercase().encode_utf16());
            run.clear();
        }
    }

    let mut out = Vec::with_capacity(text.len());
    let mut run = String::new();
    for decoded in char::decode_utf16(text.iter().copied()) {
        match decoded {
            Ok(c) => run.push(c),
            Err(e) => {
                flush(&mut run, &mut out);
                out.push(e.unpaired_surrogate());
            }
        }
    }
    flush(&mut run, &mut out);
    out
}

/// `base::UTF8ToUTF16` for the spec of a URL.
fn utf8_to_utf16(bytes: &[u8]) -> Vec<u16> {
    String::from_utf8_lossy(bytes).encode_utf16().collect()
}

/// The keyword match in `DoesQueryMatchClusterKeywords`.
fn does_query_match_cluster_keywords(
    find_nodes: &[QueryNode],
    cluster_keywords: &[Vec<u16>],
) -> bool {
    // All of the cluster's keywords go into `find_in_words`. Each keyword may
    // have multiple terms, so extract the words from each one.
    let mut find_in_words = Vec::new();
    for keyword in cluster_keywords {
        find_in_words.extend(extract_query_words(&to_lower(keyword)));
    }
    does_query_match_words(&find_in_words, find_nodes, false)
}

/// `MarkMatchesAndGetScore`: records the match positions of the label and of
/// each visible visit, and returns the total score of the matches.
fn mark_matches_and_get_score(find_nodes: &[QueryNode], cluster: &mut Cluster) -> f32 {
    let mut total_matching_visit_score = 0.0f32;

    if let Some(label) = &cluster.label {
        if let Some(positions) = does_query_match_text(label, find_nodes) {
            cluster.label_match_positions = positions;
            total_matching_visit_score += 1.0;
        }
    }

    for visit in &mut cluster.visits {
        // 0-scored and Hidden visits should not be considered; they should not
        // be shown even if the cluster matches the query; nor should they
        // surface the cluster even if the visit matches the query.
        if visit.score == 0.0 || visit.interaction_state == InteractionState::Hidden {
            continue;
        }

        let mut match_found = false;

        // Search through the visible elements and highlight match positions.
        let url_for_display_lower = to_lower(&visit.url_for_display);
        if let Some(positions) = does_query_match_text(&url_for_display_lower, find_nodes) {
            visit.url_for_display_match_positions = positions;
            match_found = true;
        }
        let title_lower = to_lower(visit.annotated_visit.url_row.title());
        if let Some(positions) = does_query_match_text(&title_lower, find_nodes) {
            visit.title_match_positions = positions;
            match_found = true;
        }

        // If we couldn't find it in the visible elements, try a second search
        // where we put all the text into one bag and try again. We need to do
        // this to be as exhaustive as History.
        if !match_found {
            let url_lower = to_lower(&utf8_to_utf16(
                visit.annotated_visit.url_row.url().possibly_invalid_spec(),
            ));
            let mut find_in_words = Vec::new();
            find_in_words.extend(extract_query_words(&url_lower));
            find_in_words.extend(extract_query_words(&url_for_display_lower));
            find_in_words.extend(extract_query_words(&title_lower));
            match_found |= does_query_match_words(&find_in_words, find_nodes, false);
        }

        if match_found {
            visit.matches_search_query = true;
            debug_assert!(visit.score > 0.0);
            total_matching_visit_score += visit.score;
        }
    }

    total_matching_visit_score
}

/// `PromoteMatchingVisitsAboveNonMatchingVisits`.
fn promote_matching_visits_above_non_matching_visits(
    config: &Config,
    cluster_visits: &mut [ClusterVisit],
    label_source: LabelSource,
) {
    let min_score = config.min_score_to_always_show_above_the_fold;
    for visit in cluster_visits.iter_mut() {
        if visit.matches_search_query {
            // Smash all matching scores into the range that's above the fold.
            visit.score = (min_score + f64::from(visit.score) * (1.0 - min_score)) as f32;
        } else if label_source == LabelSource::UngroupedVisits {
            // When dealing with a fake cluster of ungrouped visits, completely
            // zero out the score of non-matching visits.
            visit.score = 0.0;
        } else {
            // Smash all non-matching scores into the range that's below the
            // fold.
            visit.score = (f64::from(visit.score) * min_score) as f32;
        }
    }
    stable_sort_visits(cluster_visits);
}

/// `StableSortVisits`: higher scored visits first, then more recent visits.
pub fn stable_sort_visits(visits: &mut [ClusterVisit]) {
    visits.sort_by(|v1, v2| {
        if v1.score != v2.score {
            // Higher scored visits go BEFORE lower scored visits.
            return v2.score.partial_cmp(&v1.score).unwrap_or(Ordering::Equal);
        }
        // More recent visits go BEFORE older visits.
        v2.annotated_visit
            .visit_row
            .visit_time
            .cmp(&v1.annotated_visit.visit_row.visit_time)
    });
}

/// `ApplySearchQuery`: keeps only the clusters that match `query`, and
/// records each cluster's search match score.
pub fn apply_search_query(config: &Config, query: &str, clusters: &mut Vec<Cluster>) {
    if query.is_empty() {
        return;
    }

    // Extract query nodes from the query string.
    let query16: Vec<u16> = query.encode_utf16().collect();
    let find_nodes = parse_query_nodes(&query16, MatchingAlgorithm::AlwaysPrefixSearch);

    // Move all the passed in `clusters` into `all_clusters`, and start
    // rebuilding `clusters` to only contain the matching ones.
    let all_clusters = std::mem::take(clusters);
    for mut cluster in all_clusters {
        let total_matching_visit_score = mark_matches_and_get_score(&find_nodes, &mut cluster);
        debug_assert!(total_matching_visit_score >= 0.0);

        if total_matching_visit_score > 0.0 && config.rescore_visits_within_clusters_for_query {
            promote_matching_visits_above_non_matching_visits(
                config,
                &mut cluster.visits,
                cluster.label_source,
            );
        }

        cluster.search_match_score = total_matching_visit_score;
        if does_query_match_cluster_keywords(&find_nodes, &cluster.get_keywords()) {
            // Cluster keyword matches are worth three points.
            cluster.search_match_score += 3.0;
        }

        if cluster.search_match_score > 0.0 {
            // Move the matching clusters into the final list.
            clusters.push(cluster);
        }
    }

    if config.sort_clusters_within_batch_for_query {
        // Higher scored clusters go BEFORE lower scored clusters.
        clusters.sort_by(|c1, c2| {
            c2.search_match_score
                .partial_cmp(&c1.search_match_score)
                .unwrap_or(Ordering::Equal)
        });
    }
}

/// `CullNonProminentOrDuplicateClusters`.
///
/// `seen_single_visit_cluster_urls` carries the URLs of the single-visit
/// non-prominent clusters that were already kept, across calls.
pub fn cull_non_prominent_or_duplicate_clusters(
    config: &Config,
    query: &str,
    clusters: &mut Vec<Cluster>,
    seen_single_visit_cluster_urls: &mut BTreeSet<GURL>,
) {
    if config.should_show_all_clusters_unconditionally_on_prominent_ui_surfaces {
        // Do not cull if we should just show everything.
        return;
    }

    if query.is_empty() {
        // For the empty-query state, only show clusters with
        // `should_show_on_prominent_ui_surfaces` set to true. This restriction
        // is NOT applied when the user is searching for a specific keyword.
        clusters.retain(|cluster| cluster.should_show_on_prominent_ui_surfaces);
    } else {
        clusters.retain(|cluster| {
            // Erase all duplicate single-visit non-prominent clusters.
            if !cluster.should_show_on_prominent_ui_surfaces && cluster.visits.len() == 1 {
                if let Some(visit) = cluster.visits.first() {
                    return seen_single_visit_cluster_urls.insert(visit.url_for_deduping.clone());
                }
            }
            true
        });
    }
}

/// `CullVisitsThatShouldBeHidden`.
pub fn cull_visits_that_should_be_hidden(
    config: &Config,
    clusters: &mut Vec<Cluster>,
    is_zero_query_state: bool,
) {
    // When searching for something, even clusters with one visit only should be
    // shown. If there's no query, we want at least two.
    let min_visits: usize = if is_zero_query_state { 2 } else { 1 };

    clusters.retain_mut(|cluster| {
        let mut index: usize = 0;
        cluster.visits.retain(|visit| {
            let current_index = index;
            index += 1;

            // Easy cases: cull all zero-score and explicitly Hidden visits.
            if visit.score == 0.0 || visit.interaction_state == InteractionState::Hidden {
                return false;
            }

            // Cull Done visits if the user is not searching for something too.
            if is_zero_query_state && visit.interaction_state == InteractionState::Done {
                return false;
            }

            // Always leave alone high scoring visits.
            if f64::from(visit.score) >= config.min_score_to_always_show_above_the_fold {
                return true;
            }

            // At this point we know we have a low-scoring visit. If we haven't
            // shown enough visits above the fold yet, admit these low-score
            // ones first.
            current_index < config.num_visits_to_always_show_above_the_fold
        });
        cluster.visits.len() >= min_visits
    });
}

/// `CoalesceRelatedSearches`.
pub fn coalesce_related_searches(clusters: &mut [Cluster]) {
    const MAX_RELATED_SEARCHES: usize = 5;
    for cluster in clusters.iter_mut() {
        'visits: for visit in &cluster.visits {
            // Coalesce the unique related searches of this visit into the
            // cluster until the cap is reached.
            for search_query in &visit.annotated_visit.content_annotations.related_searches {
                if cluster.related_searches.len() >= MAX_RELATED_SEARCHES {
                    // Stop processing this cluster, as the C++ does.
                    break 'visits;
                }
                if !cluster.related_searches.contains(search_query) {
                    cluster.related_searches.push(search_query.clone());
                }
            }
        }
    }
}

/// `SortClusters`: sorts the visits within each cluster, then sorts the
/// clusters reverse-chronologically by their highest scored visit.
pub fn sort_clusters(clusters: &mut [Cluster]) {
    for cluster in clusters.iter_mut() {
        stable_sort_visits(&mut cluster.visits);
    }

    clusters.sort_by(|c1, c2| {
        if cluster_is_before(c1, c2) {
            Ordering::Less
        } else if cluster_is_before(c2, c1) {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });
}

/// The comparator of `SortClusters`. Clusters without visits go last.
fn cluster_is_before(c1: &Cluster, c2: &Cluster) -> bool {
    match (c1.visits.first(), c2.visits.first()) {
        (None, _) => false,
        (Some(_), None) => true,
        // More recent clusters go BEFORE older clusters.
        (Some(v1), Some(v2)) => {
            v1.annotated_visit.visit_row.visit_time > v2.annotated_visit.visit_row.visit_time
        }
    }
}

/// `IsUIRequestSource`.
pub fn is_ui_request_source(source: ClusteringRequestSource) -> bool {
    match source {
        ClusteringRequestSource::AllKeywordCacheRefresh
        | ClusteringRequestSource::ShortKeywordCacheRefresh => false,
        ClusteringRequestSource::JourneysPage | ClusteringRequestSource::NewTabPage => true,
    }
}

/// `IsShownVisitCandidate`.
pub fn is_shown_visit_candidate(visit: &ClusterVisit) -> bool {
    visit.score > 0.0
        && visit.interaction_state != InteractionState::Hidden
        && !visit.annotated_visit.url_row.title().is_empty()
}

/// `IsVisitInCategories`.
pub fn is_visit_in_categories(visit: &ClusterVisit, categories: &BTreeSet<String>) -> bool {
    visit
        .annotated_visit
        .content_annotations
        .model_annotations
        .categories
        .iter()
        .any(|visit_category| categories.contains(&visit_category.id))
}

/// `IsClusterInCategories`.
pub fn is_cluster_in_categories(cluster: &Cluster, categories: &BTreeSet<String>) -> bool {
    cluster
        .visits
        .iter()
        .filter(|visit| is_shown_visit_candidate(visit))
        .any(|visit| is_visit_in_categories(visit, categories))
}

/// `GetClusterCategoryIds`.
pub fn get_cluster_category_ids(cluster: &Cluster) -> BTreeSet<String> {
    cluster
        .visits
        .iter()
        .flat_map(|visit| {
            visit
                .annotated_visit
                .content_annotations
                .model_annotations
                .categories
                .iter()
                .map(|visit_category| visit_category.id.clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{Time, TimeDelta};
    use components_history_s2::history_types::{AnnotatedVisit, ClusterId, ClusterKeywordData};
    use std::collections::BTreeMap;

    /// The time of `GetHardcodedTestVisits` for "now". The C++ fixtures use
    /// `base::Time::Now()`; these use a fixed time so the tests are stable.
    fn fixture_now() -> Time {
        Time::from_time_t(1_000_000_000)
    }

    /// The hardcoded visits of `history_clusters_service_test_api.cc`, with
    /// `Time::Now() - d` replaced by `fixture_now() - d`. The URLs are not set:
    /// the matching tests that read them are not ported (see `lib.rs`).
    fn hardcoded_annotated_visit(visit_id: i64) -> AnnotatedVisit {
        let (title, days_ago) = match visit_id {
            1 => ("Search Engine Title", 2),
            2 => ("Code Storage Title", 1),
            3 => ("Synched visit", 1),
            4 => ("31 day old visit", 60),
            5 => ("second-1-day-old-visit", 1),
            _ => panic!("no hardcoded visit {visit_id}"),
        };
        let mut visit = AnnotatedVisit::default();
        visit
            .url_row
            .set_title(&title.encode_utf16().collect::<Vec<u16>>());
        visit.visit_row.visit_id = visit_id;
        visit.visit_row.visit_time = fixture_now() - TimeDelta::from_days(days_ago);
        visit
    }

    /// `GetHardcodedClusterVisit(visit_id, score)`.
    fn hardcoded_cluster_visit(visit_id: i64, score: f32) -> ClusterVisit {
        ClusterVisit {
            annotated_visit: hardcoded_annotated_visit(visit_id),
            score,
            ..ClusterVisit::default()
        }
    }

    fn keywords(words: &[&str]) -> BTreeMap<Vec<u16>, ClusterKeywordData> {
        words
            .iter()
            .map(|word| (word.encode_utf16().collect(), ClusterKeywordData::default()))
            .collect()
    }

    fn make_cluster(
        id: u64,
        visits: &[ClusterVisit],
        keyword_map: BTreeMap<Vec<u16>, ClusterKeywordData>,
    ) -> Cluster {
        Cluster::new(
            ClusterId::new(id),
            visits,
            keyword_map,
            false,
            None,
            None,
            Vec::new(),
            Vec::new(),
            0.0,
        )
    }

    /// `IsShownVisitCandidate` does not read the URL, so the fixtures use the
    /// default `GURL`. The C++ tests use `https://two.com/`.
    fn default_annotated_visit(visit_id: i64, time: Time) -> AnnotatedVisit {
        let mut visit = AnnotatedVisit::default();
        visit
            .url_row
            .set_title(&"sometitle".encode_utf16().collect::<Vec<u16>>());
        visit.visit_row.visit_id = visit_id;
        visit.visit_row.visit_time = time;
        visit
    }

    fn cluster_visit_with(score: f32, title: &str) -> ClusterVisit {
        let mut annotated = default_annotated_visit(2, Time::from_time_t(10));
        annotated
            .url_row
            .set_title(&title.encode_utf16().collect::<Vec<u16>>());
        ClusterVisit {
            annotated_visit: annotated,
            score,
            ..ClusterVisit::default()
        }
    }

    #[test]
    fn is_shown_visit_candidate_zero_score() {
        assert!(!is_shown_visit_candidate(&cluster_visit_with(
            0.0,
            "sometitle"
        )));
    }

    #[test]
    fn is_shown_visit_candidate_hidden() {
        let mut cluster_visit = cluster_visit_with(1.0, "sometitle");
        cluster_visit.interaction_state = InteractionState::Hidden;
        assert!(!is_shown_visit_candidate(&cluster_visit));
    }

    #[test]
    fn is_shown_visit_candidate_no_title() {
        assert!(!is_shown_visit_candidate(&cluster_visit_with(0.0, "")));
    }

    #[test]
    fn is_shown_visit_candidate_with_title() {
        assert!(is_shown_visit_candidate(&cluster_visit_with(
            1.0,
            "sometitle"
        )));
    }

    #[test]
    fn sort_clusters() {
        let mut clusters = vec![
            make_cluster(
                0,
                &[
                    hardcoded_cluster_visit(2, 0.5),
                    hardcoded_cluster_visit(1, 0.9),
                ],
                BTreeMap::new(),
            ),
            make_cluster(0, &[hardcoded_cluster_visit(3, 0.1)], BTreeMap::new()),
        ];

        super::sort_clusters(&mut clusters);

        assert_eq!(clusters.len(), 2);
        let visits = &clusters[0].visits;
        assert_eq!(visits.len(), 1);
        assert!((visits[0].score - 0.1).abs() < 1e-6);
        let visits = &clusters[1].visits;
        assert_eq!(visits.len(), 2);
        assert!((visits[0].score - 0.9).abs() < 1e-6);
        assert!((visits[1].score - 0.5).abs() < 1e-6);
    }

    #[test]
    fn coalesce_related_searches() {
        let mut visit1 = hardcoded_cluster_visit(1, 0.5);
        visit1.annotated_visit.content_annotations.related_searches =
            vec!["search1".into(), "search2".into(), "search3".into()];
        let mut visit2 = hardcoded_cluster_visit(2, 0.5);
        visit2.annotated_visit.content_annotations.related_searches =
            vec!["search4".into(), "search5".into(), "search6".into()];
        let mut clusters = vec![Cluster {
            visits: vec![visit1, visit2],
            ..Cluster::default()
        }];

        super::coalesce_related_searches(&mut clusters);

        assert_eq!(
            clusters[0].related_searches,
            ["search1", "search2", "search3", "search4", "search5"]
        );
    }

    #[test]
    fn coalesce_related_searches_handles_multiple_clusters_truncation() {
        let mut visit = hardcoded_cluster_visit(1, 0.5);
        visit.annotated_visit.content_annotations.related_searches = vec![
            "search1".into(),
            "search2".into(),
            "search3".into(),
            "search4".into(),
            "search5".into(),
            "search6".into(),
            "search7".into(),
        ];
        let cluster = Cluster {
            visits: vec![visit],
            ..Cluster::default()
        };
        // Deliberately push two instances of the same cluster into the vector.
        let mut clusters = vec![cluster.clone(), cluster];

        super::coalesce_related_searches(&mut clusters);

        let expected = ["search1", "search2", "search3", "search4", "search5"];
        assert_eq!(clusters[0].related_searches, expected);
        assert_eq!(clusters[1].related_searches, expected);
    }

    #[test]
    fn cull_visits_that_should_be_hidden() {
        let mut all_clusters: Vec<Cluster> = Vec::new();
        let mut add_cluster = |cluster_id: u64, visit_scores: &[f32]| {
            let visits: Vec<ClusterVisit> = visit_scores
                .iter()
                .map(|score| hardcoded_cluster_visit(1, *score))
                .collect();
            all_clusters.push(Cluster {
                cluster_id: ClusterId::new(cluster_id),
                visits,
                keyword_to_data_map: keywords(&["keyword"]),
                ..Cluster::default()
            });
        };

        // High scoring visits should always be above the fold.
        add_cluster(0, &[1.0, 0.8, 0.5, 0.5, 0.5]);
        // Low scoring visits should be above the fold only if they're one of
        // top 4.
        add_cluster(1, &[0.4, 0.4, 0.4, 0.4, 0.4]);
        // 0 scoring visits should never be above the fold.
        add_cluster(2, &[0.0, 0.0, 0.8, 0.8]);
        // Clusters with 1 visit after filtering should be removed.
        add_cluster(3, &[0.8, 0.0]);
        // Clusters with 0 visits after filtering should be removed.
        add_cluster(4, &[0.0, 0.0]);
        // Hidden and Done visits can be culled out.
        add_cluster(5, &[1.0, 1.0, 1.0, 1.0]);
        all_clusters[5].visits[0].interaction_state = InteractionState::Hidden;
        all_clusters[5].visits[1].interaction_state = InteractionState::Done;

        let config = Config::default();
        {
            // Test the zero-query state.
            let mut clusters = all_clusters.clone();
            super::cull_visits_that_should_be_hidden(&config, &mut clusters, true);
            assert_eq!(clusters.len(), 4);
            // No visits are hidden as they are all high-scoring.
            assert_eq!(clusters[0].cluster_id, ClusterId::new(0));
            assert_eq!(clusters[0].visits.len(), 5);
            // 1 visit could have been shown but is below the fold due to score.
            assert_eq!(clusters[1].cluster_id, ClusterId::new(1));
            assert_eq!(clusters[1].visits.len(), 4);
            // No visits that should actually be shown are hidden.
            assert_eq!(clusters[2].cluster_id, ClusterId::new(2));
            assert_eq!(clusters[2].visits.len(), 2);
            // No visits that should actually be shown are hidden.
            assert_eq!(clusters[3].cluster_id, ClusterId::new(5));
            assert_eq!(clusters[3].visits.len(), 2);
        }
        {
            // Test the queried state with a higher threshold of required
            // visits.
            let mut clusters = all_clusters.clone();
            super::cull_visits_that_should_be_hidden(&config, &mut clusters, false);
            // Cluster id = 3, with 1 visit after filtering should no longer be
            // removed.
            assert_eq!(clusters.len(), 5);
            assert_eq!(clusters[3].cluster_id, ClusterId::new(3));
            assert_eq!(clusters[3].visits.len(), 1);
            // Cluster id = 5, with a Done visit, should have that Done visit
            // visible.
            assert_eq!(clusters[4].cluster_id, ClusterId::new(5));
            assert_eq!(clusters[4].visits.len(), 3);
        }
    }
}
