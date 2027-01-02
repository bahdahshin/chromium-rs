// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/context_hub/topics/topic_feedback_conversions.{h,cc}`.
//!
//! Conversions between the fishfood Topic feedback mojom structs and the
//! `Value` form persisted under the Topics fishfood feedback pref. Each topic's
//! feedback is stored as one dictionary keyed by its topic id.

use chromium_base::time::Time;
use chromium_base::value::{Dict, List, Value};
use components_prefs_s2::value_conv::{time_to_value, value_to_time};

use crate::context_hub_mojom::{
    DuplicateTopicSnapshot, TopicCollectionFeedback, TopicDefectCategory, TopicFeedback,
    TopicQueryFeedback, TopicRating, TopicSnapshot,
};

// Dictionary keys. Shared names (e.g. `title`, `visit_times`) are used at more
// than one nesting level.
const SNAPSHOT_KEY: &str = "snapshot";
const RATING_KEY: &str = "rating";
const LIKED_KEY: &str = "liked";
const DEFECTS_KEY: &str = "defects";
const COMMENT_KEY: &str = "comment";
const QUERY_FEEDBACKS_KEY: &str = "query_feedbacks";
const REJECTED_VISITS_KEY: &str = "rejected_visits";
const DUPLICATE_OF_KEY: &str = "duplicate_of";
const COLLECTION_FEEDBACKS_KEY: &str = "collection_feedbacks";
const REJECTED_ITEM_VISITS_KEY: &str = "rejected_item_visits";
const ID_KEY: &str = "id";
const TITLE_KEY: &str = "title";
const EMOJI_KEY: &str = "emoji";
const OVERVIEW_KEY: &str = "overview";
const VISIT_TIMES_KEY: &str = "visit_times";
const TIME_RATED_KEY: &str = "time_rated";
const INDEX_KEY: &str = "index";
const QUERY_TEXT_KEY: &str = "query_text";

fn times_to_list(times: &[Time]) -> List {
    times.iter().map(|&time| time_to_value(time)).collect()
}

/// Returns an empty vector if `list` is absent; skips elements that are not
/// valid times.
fn times_from_list(list: Option<&List>) -> Vec<Time> {
    list.map(|list| list.iter().filter_map(value_to_time).collect())
        .unwrap_or_default()
}

fn snapshot_to_dict(snapshot: &TopicSnapshot) -> Dict {
    let mut dict = Dict::new();
    dict.insert(TITLE_KEY.to_string(), Value::from(snapshot.title.as_str()));
    if !snapshot.emoji.is_empty() {
        dict.insert(EMOJI_KEY.to_string(), Value::from(snapshot.emoji.as_str()));
    }
    if !snapshot.overview.is_empty() {
        dict.insert(
            OVERVIEW_KEY.to_string(),
            Value::from(snapshot.overview.as_str()),
        );
    }
    dict.insert(
        VISIT_TIMES_KEY.to_string(),
        Value::List(times_to_list(&snapshot.visit_times)),
    );
    dict.insert(
        TIME_RATED_KEY.to_string(),
        time_to_value(snapshot.time_rated),
    );
    dict
}

/// Returns `None` if `dict` is absent or lacks a title or time_rated.
fn snapshot_from_dict(dict: Option<&Dict>) -> Option<TopicSnapshot> {
    let dict = dict?;
    let title = dict.get(TITLE_KEY).and_then(Value::as_str)?;
    let time_rated = dict.get(TIME_RATED_KEY).and_then(value_to_time)?;
    Some(TopicSnapshot {
        title: title.to_string(),
        emoji: dict
            .get(EMOJI_KEY)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        overview: dict
            .get(OVERVIEW_KEY)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        visit_times: times_from_list(dict.get(VISIT_TIMES_KEY).and_then(Value::as_list)),
        time_rated,
    })
}

fn defects_to_list(defects: &[TopicDefectCategory]) -> List {
    defects
        .iter()
        .map(|defect| Value::Int(defect.value()))
        .collect()
}

/// Skips non-integer values and categories unknown to this build.
fn defects_from_list(list: Option<&List>) -> Vec<TopicDefectCategory> {
    list.map(|list| {
        list.iter()
            .filter_map(Value::as_int)
            .filter_map(TopicDefectCategory::from_i32)
            .collect()
    })
    .unwrap_or_default()
}

fn query_feedbacks_to_list(query_feedbacks: &[TopicQueryFeedback]) -> List {
    query_feedbacks
        .iter()
        .map(|query_feedback| {
            let mut dict = Dict::new();
            dict.insert(INDEX_KEY.to_string(), Value::Int(query_feedback.index));
            dict.insert(
                QUERY_TEXT_KEY.to_string(),
                Value::from(query_feedback.query_text.as_str()),
            );
            dict.insert(LIKED_KEY.to_string(), Value::Bool(query_feedback.liked));
            Value::Dict(dict)
        })
        .collect()
}

/// Skips elements that are not dictionaries or lack any field, and negative
/// indexes.
fn query_feedbacks_from_list(list: Option<&List>) -> Vec<TopicQueryFeedback> {
    let Some(list) = list else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|value| {
            let dict = value.as_dict()?;
            let index = dict.get(INDEX_KEY).and_then(Value::as_int)?;
            let query_text = dict.get(QUERY_TEXT_KEY).and_then(Value::as_str)?;
            let liked = dict.get(LIKED_KEY).and_then(Value::as_bool)?;
            if index < 0 {
                return None;
            }
            Some(TopicQueryFeedback {
                index,
                query_text: query_text.to_string(),
                liked,
            })
        })
        .collect()
}

fn duplicate_to_dict(duplicate: &DuplicateTopicSnapshot) -> Dict {
    let mut dict = Dict::new();
    dict.insert(ID_KEY.to_string(), Value::from(duplicate.id.as_str()));
    dict.insert(TITLE_KEY.to_string(), Value::from(duplicate.title.as_str()));
    dict.insert(
        VISIT_TIMES_KEY.to_string(),
        Value::List(times_to_list(&duplicate.visit_times)),
    );
    dict
}

/// Returns `None` if `dict` is absent or lacks an id or title.
fn duplicate_from_dict(dict: Option<&Dict>) -> Option<DuplicateTopicSnapshot> {
    let dict = dict?;
    let id = dict.get(ID_KEY).and_then(Value::as_str)?;
    let title = dict.get(TITLE_KEY).and_then(Value::as_str)?;
    Some(DuplicateTopicSnapshot {
        id: id.to_string(),
        title: title.to_string(),
        visit_times: times_from_list(dict.get(VISIT_TIMES_KEY).and_then(Value::as_list)),
    })
}

/// A missing, non-integer or unknown rating reads as `Unrated`.
fn rating_from_int(raw_rating: Option<i32>) -> TopicRating {
    raw_rating
        .and_then(TopicRating::from_i32)
        .unwrap_or(TopicRating::Unrated)
}

fn collection_feedbacks_to_list(collection_feedbacks: &[TopicCollectionFeedback]) -> List {
    collection_feedbacks
        .iter()
        .map(|collection_feedback| {
            let mut dict = Dict::new();
            dict.insert(
                TITLE_KEY.to_string(),
                Value::from(collection_feedback.title.as_str()),
            );
            dict.insert(
                RATING_KEY.to_string(),
                Value::Int(collection_feedback.rating.value()),
            );
            dict.insert(
                REJECTED_ITEM_VISITS_KEY.to_string(),
                Value::List(times_to_list(&collection_feedback.rejected_item_visits)),
            );
            Value::Dict(dict)
        })
        .collect()
}

/// Skips elements that are not dictionaries or lack a title.
fn collection_feedbacks_from_list(list: Option<&List>) -> Vec<TopicCollectionFeedback> {
    let Some(list) = list else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|value| {
            let dict = value.as_dict()?;
            let title = dict.get(TITLE_KEY).and_then(Value::as_str)?;
            Some(TopicCollectionFeedback {
                title: title.to_string(),
                rating: rating_from_int(dict.get(RATING_KEY).and_then(Value::as_int)),
                rejected_item_visits: times_from_list(
                    dict.get(REJECTED_ITEM_VISITS_KEY).and_then(Value::as_list),
                ),
            })
        })
        .collect()
}

/// `TopicFeedbackToDict`: serializes `feedback` without its `id`, which is the
/// key of the enclosing pref entry.
pub fn topic_feedback_to_dict(feedback: &TopicFeedback) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        SNAPSHOT_KEY.to_string(),
        Value::Dict(snapshot_to_dict(&feedback.snapshot)),
    );
    dict.insert(RATING_KEY.to_string(), Value::Int(feedback.rating.value()));
    dict.insert(
        DEFECTS_KEY.to_string(),
        Value::List(defects_to_list(&feedback.defects)),
    );
    if !feedback.comment.is_empty() {
        dict.insert(
            COMMENT_KEY.to_string(),
            Value::from(feedback.comment.as_str()),
        );
    }
    dict.insert(
        QUERY_FEEDBACKS_KEY.to_string(),
        Value::List(query_feedbacks_to_list(&feedback.query_feedbacks)),
    );
    dict.insert(
        REJECTED_VISITS_KEY.to_string(),
        Value::List(times_to_list(&feedback.rejected_visits)),
    );
    if let Some(duplicate_of) = &feedback.duplicate_of {
        dict.insert(
            DUPLICATE_OF_KEY.to_string(),
            Value::Dict(duplicate_to_dict(duplicate_of)),
        );
    }
    dict.insert(
        COLLECTION_FEEDBACKS_KEY.to_string(),
        Value::List(collection_feedbacks_to_list(&feedback.collection_feedbacks)),
    );
    dict
}

/// `TopicFeedbackFromDict`: deserializes the dictionary stored for `topic_id`.
/// Returns `None` only if the snapshot's required fields (title, time_rated)
/// are missing or malformed. Everything else is parsed leniently.
pub fn topic_feedback_from_dict(topic_id: &str, dict: &Dict) -> Option<TopicFeedback> {
    let snapshot = snapshot_from_dict(dict.get(SNAPSHOT_KEY).and_then(Value::as_dict))?;
    Some(TopicFeedback {
        id: topic_id.to_string(),
        snapshot,
        rating: rating_from_int(dict.get(RATING_KEY).and_then(Value::as_int)),
        defects: defects_from_list(dict.get(DEFECTS_KEY).and_then(Value::as_list)),
        comment: dict
            .get(COMMENT_KEY)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        query_feedbacks: query_feedbacks_from_list(
            dict.get(QUERY_FEEDBACKS_KEY).and_then(Value::as_list),
        ),
        rejected_visits: times_from_list(dict.get(REJECTED_VISITS_KEY).and_then(Value::as_list)),
        duplicate_of: duplicate_from_dict(dict.get(DUPLICATE_OF_KEY).and_then(Value::as_dict)),
        collection_feedbacks: collection_feedbacks_from_list(
            dict.get(COLLECTION_FEEDBACKS_KEY).and_then(Value::as_list),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    const TOPIC_ID: &str = "topic_1";

    fn fixed_time() -> Time {
        Time::from_time_t(1_700_000_000)
    }

    fn dict_of(entries: Vec<(&str, Value)>) -> Dict {
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect()
    }

    /// Builds a TopicFeedback with every field populated.
    fn make_full_feedback() -> TopicFeedback {
        let now = fixed_time();
        TopicFeedback {
            id: TOPIC_ID.to_string(),
            snapshot: TopicSnapshot {
                title: "Topic title".to_string(),
                emoji: "🔵".to_string(),
                overview: "Topic overview.".to_string(),
                visit_times: vec![
                    now - TimeDelta::from_hours(2),
                    now - TimeDelta::from_hours(1),
                ],
                time_rated: now,
            },
            rating: TopicRating::Disliked,
            defects: vec![
                TopicDefectCategory::TooBroad,
                TopicDefectCategory::Other,
                TopicDefectCategory::Outdated,
            ],
            comment: "Feedback comment.".to_string(),
            query_feedbacks: vec![
                TopicQueryFeedback {
                    index: 0,
                    query_text: "Query one".to_string(),
                    liked: true,
                },
                TopicQueryFeedback {
                    index: 2,
                    query_text: "Query two".to_string(),
                    liked: false,
                },
            ],
            rejected_visits: vec![now - TimeDelta::from_hours(1)],
            duplicate_of: Some(DuplicateTopicSnapshot {
                id: "topic_dup".to_string(),
                title: "Duplicate title".to_string(),
                visit_times: vec![now - TimeDelta::from_days(1)],
            }),
            collection_feedbacks: vec![
                TopicCollectionFeedback {
                    title: "Collection one".to_string(),
                    rating: TopicRating::Liked,
                    rejected_item_visits: vec![now - TimeDelta::from_hours(2)],
                },
                TopicCollectionFeedback {
                    title: "Collection two".to_string(),
                    rating: TopicRating::Unrated,
                    rejected_item_visits: vec![now - TimeDelta::from_hours(1)],
                },
            ],
        }
    }

    /// Builds a TopicFeedback with only the required fields set.
    fn make_minimal_feedback() -> TopicFeedback {
        TopicFeedback {
            id: TOPIC_ID.to_string(),
            snapshot: TopicSnapshot {
                title: "Title".to_string(),
                emoji: String::new(),
                overview: String::new(),
                visit_times: Vec::new(),
                time_rated: fixed_time(),
            },
            rating: TopicRating::Unrated,
            defects: Vec::new(),
            comment: String::new(),
            query_feedbacks: Vec::new(),
            rejected_visits: Vec::new(),
            duplicate_of: None,
            collection_feedbacks: Vec::new(),
        }
    }

    /// The smallest dictionary that `topic_feedback_from_dict` accepts.
    fn make_minimal_dict() -> Dict {
        dict_of(vec![(
            "snapshot",
            Value::Dict(dict_of(vec![
                ("title", Value::from("Title")),
                ("time_rated", time_to_value(fixed_time())),
            ])),
        )])
    }

    fn snapshot_dict(dict: &Dict) -> &Dict {
        dict.get("snapshot").and_then(Value::as_dict).unwrap()
    }

    #[test]
    fn round_trips_all_fields() {
        let expected = make_full_feedback();
        let actual = topic_feedback_from_dict(TOPIC_ID, &topic_feedback_to_dict(&expected));
        assert_eq!(Some(expected), actual);
    }

    #[test]
    fn round_trips_minimal_fields() {
        let expected = make_minimal_feedback();
        let actual = topic_feedback_from_dict(TOPIC_ID, &topic_feedback_to_dict(&expected));
        assert_eq!(Some(expected), actual.clone());
        let actual = actual.unwrap();
        assert_eq!(TopicRating::Unrated, actual.rating);
        assert!(actual.comment.is_empty());
        assert!(actual.duplicate_of.is_none());
    }

    #[test]
    fn optional_fields_are_omitted_from_dict() {
        let dict = topic_feedback_to_dict(&make_minimal_feedback());
        assert!(!dict.contains_key("comment"));
        assert!(!dict.contains_key("duplicate_of"));
        assert!(!snapshot_dict(&dict).contains_key("emoji"));
        assert!(!snapshot_dict(&dict).contains_key("overview"));
    }

    #[test]
    fn uses_topic_id_argument() {
        let actual =
            topic_feedback_from_dict("other_id", &topic_feedback_to_dict(&make_full_feedback()));
        assert_eq!("other_id", actual.unwrap().id);
    }

    #[test]
    fn rejects_missing_snapshot() {
        assert!(topic_feedback_from_dict(TOPIC_ID, &Dict::new()).is_none());
        assert!(topic_feedback_from_dict(
            TOPIC_ID,
            &dict_of(vec![("snapshot", Value::from("not a dict"))])
        )
        .is_none());
    }

    #[test]
    fn rejects_snapshot_without_required_fields() {
        assert!(topic_feedback_from_dict(
            TOPIC_ID,
            &dict_of(vec![(
                "snapshot",
                Value::Dict(dict_of(vec![("title", Value::from("No time_rated"))])),
            )]),
        )
        .is_none());
        assert!(topic_feedback_from_dict(
            TOPIC_ID,
            &dict_of(vec![(
                "snapshot",
                Value::Dict(dict_of(vec![("time_rated", time_to_value(fixed_time()))])),
            )]),
        )
        .is_none());
    }

    #[test]
    fn accepts_minimal_dict() {
        let actual = topic_feedback_from_dict(TOPIC_ID, &make_minimal_dict());
        assert_eq!(Some(make_minimal_feedback()), actual);
    }

    #[test]
    fn skips_unknown_and_malformed_defects() {
        let mut dict = make_minimal_dict();
        dict.insert(
            "defects".to_string(),
            Value::List(vec![
                Value::Int(TopicDefectCategory::TooBroad.value()),
                // A category added by a newer Chrome, unknown to this one.
                Value::Int(10000),
                Value::from("not an int"),
                Value::Int(TopicDefectCategory::Other.value()),
            ]),
        );

        let actual = topic_feedback_from_dict(TOPIC_ID, &dict).unwrap();
        assert_eq!(
            vec![TopicDefectCategory::TooBroad, TopicDefectCategory::Other],
            actual.defects
        );
    }

    #[test]
    fn skips_malformed_query_feedbacks() {
        let mut dict = make_minimal_dict();
        dict.insert(
            "query_feedbacks".to_string(),
            Value::List(vec![
                Value::from("not a dict"),
                // Missing `liked`.
                Value::Dict(dict_of(vec![
                    ("index", Value::Int(0)),
                    ("query_text", Value::from("q")),
                ])),
                // Negative index.
                Value::Dict(dict_of(vec![
                    ("index", Value::Int(-1)),
                    ("query_text", Value::from("q")),
                    ("liked", Value::Bool(true)),
                ])),
                Value::Dict(dict_of(vec![
                    ("index", Value::Int(3)),
                    ("query_text", Value::from("kept")),
                    ("liked", Value::Bool(false)),
                ])),
            ]),
        );

        let actual = topic_feedback_from_dict(TOPIC_ID, &dict).unwrap();
        assert_eq!(1, actual.query_feedbacks.len());
        assert_eq!(3, actual.query_feedbacks[0].index);
        assert_eq!("kept", actual.query_feedbacks[0].query_text);
        assert!(!actual.query_feedbacks[0].liked);
    }

    #[test]
    fn skips_malformed_times() {
        let mut dict = make_minimal_dict();
        dict.insert(
            "rejected_visits".to_string(),
            Value::List(vec![Value::from("not a time"), time_to_value(fixed_time())]),
        );

        let actual = topic_feedback_from_dict(TOPIC_ID, &dict).unwrap();
        assert_eq!(vec![fixed_time()], actual.rejected_visits);
    }

    #[test]
    fn skips_malformed_collection_feedbacks() {
        let mut dict = make_minimal_dict();
        dict.insert(
            "collection_feedbacks".to_string(),
            Value::List(vec![
                Value::from("not a dict"),
                // Missing `title`.
                Value::Dict(dict_of(vec![(
                    "rating",
                    Value::Int(TopicRating::Liked.value()),
                )])),
                // An unknown rating reads as unrated, and malformed times are
                // skipped.
                Value::Dict(dict_of(vec![
                    ("title", Value::from("kept")),
                    ("rating", Value::Int(10000)),
                    (
                        "rejected_item_visits",
                        Value::List(vec![Value::from("not a time"), time_to_value(fixed_time())]),
                    ),
                ])),
            ]),
        );

        let actual = topic_feedback_from_dict(TOPIC_ID, &dict).unwrap();
        assert_eq!(1, actual.collection_feedbacks.len());
        assert_eq!("kept", actual.collection_feedbacks[0].title);
        assert_eq!(TopicRating::Unrated, actual.collection_feedbacks[0].rating);
        assert_eq!(
            vec![fixed_time()],
            actual.collection_feedbacks[0].rejected_item_visits
        );
    }

    #[test]
    fn drops_malformed_duplicate_of() {
        let mut dict = make_minimal_dict();
        // Missing `title`.
        dict.insert(
            "duplicate_of".to_string(),
            Value::Dict(dict_of(vec![("id", Value::from("topic_dup"))])),
        );

        let actual = topic_feedback_from_dict(TOPIC_ID, &dict).unwrap();
        assert!(actual.duplicate_of.is_none());
    }

    #[test]
    fn unknown_rating_reads_as_unrated() {
        let mut dict = make_minimal_dict();
        // A rating value added by a newer Chrome, unknown to this one.
        dict.insert("rating".to_string(), Value::Int(10000));

        let actual = topic_feedback_from_dict(TOPIC_ID, &dict).unwrap();
        assert_eq!(TopicRating::Unrated, actual.rating);
    }

    #[test]
    fn ignores_wrong_type_optional_fields() {
        let mut dict = make_minimal_dict();
        dict.insert("rating".to_string(), Value::from("liked"));
        dict.insert("comment".to_string(), Value::Int(42));
        dict.insert("defects".to_string(), Value::from("none"));

        let actual = topic_feedback_from_dict(TOPIC_ID, &dict).unwrap();
        assert_eq!(TopicRating::Unrated, actual.rating);
        assert!(actual.comment.is_empty());
        assert!(actual.defects.is_empty());
    }
}
