// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `critical_action_history_utils_unittest.cc`.

use super::{
    group_critical_actions_by_visit_id, CriticalActionsByVisitId,
    DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE,
};
use chromium_base::time::{Time, TimeDelta};
use components_critical_actions_s1::critical_action_types::{
    ActionSource, ActionType, CriticalActionEntry, FormFillType, FormFillTypes,
};

fn now() -> Time {
    Time::from_time_t(1_700_000_000)
}

fn seconds(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n)
}

/// `CreateAction` with the default conversation and task.
fn create_action(
    id: &str,
    visit_id: i64,
    timestamp: Time,
    action_type: ActionType,
) -> CriticalActionEntry {
    create_action_in(id, visit_id, timestamp, action_type, "conversation", "task")
}

fn create_action_in(
    id: &str,
    visit_id: i64,
    timestamp: Time,
    action_type: ActionType,
    conversation_id: &str,
    actor_task_id: &str,
) -> CriticalActionEntry {
    // Populated directly, as the C++ test does, because the builder rejects
    // ActionType::Unknown.
    CriticalActionEntry {
        critical_action_id: id.to_string(),
        visit_id,
        timestamp,
        action_type,
        action_source: ActionSource::Actor,
        conversation_id: conversation_id.to_string(),
        actor_task_id: actor_task_id.to_string(),
        ..Default::default()
    }
}

fn ids_for_visit(actions: &CriticalActionsByVisitId, visit_id: i64) -> Vec<String> {
    actions
        .get(&visit_id)
        .map(|entries| {
            entries
                .iter()
                .map(|action| action.critical_action_id.clone())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn group_empty() {
    assert!(
        group_critical_actions_by_visit_id(&[], DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE).is_empty()
    );
}

#[test]
fn groups_by_visit_id_keeping_order() {
    let result = group_critical_actions_by_visit_id(
        &[
            create_action("a", 1, now(), ActionType::FormFill),
            create_action("b", 2, now() - seconds(1), ActionType::FormFill),
            create_action(
                "c",
                1,
                now() - seconds(2),
                ActionType::GooglePasswordManager,
            ),
        ],
        DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE,
    );
    assert_eq!(result.len(), 2);
    assert_eq!(ids_for_visit(&result, 1), ["a", "c"]);
    assert_eq!(ids_for_visit(&result, 2), ["b"]);
}

#[test]
fn drops_unknown_actions() {
    let result = group_critical_actions_by_visit_id(
        &[
            create_action("unknown", 1, now(), ActionType::Unknown),
            create_action("known", 1, now() - seconds(1), ActionType::FormFill),
        ],
        DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE,
    );
    assert_eq!(ids_for_visit(&result, 1), ["known"]);
}

#[test]
fn drops_visit_with_only_unknown_actions() {
    let result = group_critical_actions_by_visit_id(
        &[create_action("unknown", 1, now(), ActionType::Unknown)],
        DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE,
    );
    assert!(result.is_empty());
}

#[test]
fn merges_duplicates_within_tolerance() {
    let result = group_critical_actions_by_visit_id(
        &[
            create_action("latest", 1, now(), ActionType::FormFill),
            create_action("dup", 1, now() - seconds(3), ActionType::FormFill),
            create_action("dup_at_edge", 1, now() - seconds(5), ActionType::FormFill),
        ],
        DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE,
    );
    assert_eq!(ids_for_visit(&result, 1), ["latest"]);
}

#[test]
fn keeps_actions_outside_tolerance() {
    let result = group_critical_actions_by_visit_id(
        &[
            create_action("latest", 1, now(), ActionType::FormFill),
            create_action(
                "just_outside",
                1,
                now() - seconds(5) - TimeDelta::from_millis(1),
                ActionType::FormFill,
            ),
        ],
        DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE,
    );
    assert_eq!(ids_for_visit(&result, 1), ["latest", "just_outside"]);
}

/// The tolerance window is relative to the most recently kept action, so a chain
/// of closely spaced logs does not collapse into a single action.
#[test]
fn tolerance_is_relative_to_last_kept_action() {
    let result = group_critical_actions_by_visit_id(
        &[
            create_action("a", 1, now(), ActionType::FormFill),
            create_action("b", 1, now() - seconds(4), ActionType::FormFill),
            create_action("c", 1, now() - seconds(8), ActionType::FormFill),
        ],
        DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE,
    );
    assert_eq!(ids_for_visit(&result, 1), ["a", "c"]);
}

#[test]
fn respects_custom_tolerance() {
    let result = group_critical_actions_by_visit_id(
        &[
            create_action("a", 1, now(), ActionType::FormFill),
            create_action("b", 1, now() - seconds(3), ActionType::FormFill),
        ],
        seconds(1),
    );
    assert_eq!(ids_for_visit(&result, 1), ["a", "b"]);
}

#[test]
fn does_not_merge_different_keys() {
    let t = now() - seconds(1);
    let result = group_critical_actions_by_visit_id(
        &[
            create_action("base", 1, now(), ActionType::FormFill),
            create_action("other_type", 1, t, ActionType::GooglePasswordManager),
            create_action_in(
                "other_conversation",
                1,
                t,
                ActionType::FormFill,
                "conversation2",
                "task",
            ),
            create_action_in(
                "other_task",
                1,
                t,
                ActionType::FormFill,
                "conversation",
                "task2",
            ),
            create_action("other_visit", 2, t, ActionType::FormFill),
        ],
        DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE,
    );
    assert_eq!(
        ids_for_visit(&result, 1),
        ["base", "other_type", "other_conversation", "other_task"]
    );
    assert_eq!(ids_for_visit(&result, 2), ["other_visit"]);
}

#[test]
fn merges_form_fill_types_of_granular_form_fills() {
    let mut autofill = create_action("autofill", 1, now(), ActionType::FormFillContactInfo);
    autofill.metadata = r#"{"form_fill_types":["ADDRESS","NAME"]}"#.to_string();
    let mut actor = create_action(
        "actor",
        1,
        now() - seconds(2),
        ActionType::FormFillContactInfo,
    );
    actor.metadata = r#"{"form_fill_types":["ADDRESS","EMAIL"]}"#.to_string();
    // Records without attributes still merge, and add nothing.
    let actor_no_types = create_action(
        "actor_no_types",
        1,
        now() - seconds(3),
        ActionType::FormFillContactInfo,
    );
    // A different group is never merged with contact info.
    let mut card = create_action("card", 1, now() - seconds(1), ActionType::FormFillPayments);
    card.metadata = r#"{"form_fill_types":["CREDIT_CARD"]}"#.to_string();

    let result = group_critical_actions_by_visit_id(
        &[autofill, card, actor, actor_no_types],
        DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE,
    );

    assert_eq!(ids_for_visit(&result, 1), ["autofill", "card"]);
    assert_eq!(
        result[&1][0].get_form_fill_types(),
        FormFillTypes::from_iter([
            FormFillType::Address,
            FormFillType::Name,
            FormFillType::Email
        ])
    );
    assert_eq!(
        result[&1][1].get_form_fill_types(),
        FormFillTypes::from_iter([FormFillType::CreditCard])
    );
}

#[test]
fn does_not_merge_form_fill_types_outside_tolerance() {
    let mut latest = create_action("latest", 1, now(), ActionType::FormFillContactInfo);
    latest.metadata = r#"{"form_fill_types":["ADDRESS"]}"#.to_string();
    let mut older = create_action(
        "older",
        1,
        now() - seconds(6),
        ActionType::FormFillContactInfo,
    );
    older.metadata = r#"{"form_fill_types":["PHONE"]}"#.to_string();

    let result = group_critical_actions_by_visit_id(
        &[latest, older],
        DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE,
    );

    assert_eq!(ids_for_visit(&result, 1), ["latest", "older"]);
    assert_eq!(
        result[&1][0].get_form_fill_types(),
        FormFillTypes::from_iter([FormFillType::Address])
    );
    assert_eq!(
        result[&1][1].get_form_fill_types(),
        FormFillTypes::from_iter([FormFillType::Phone])
    );
}

/// A duplicate merges into the most recently kept action of its group, not the
/// first one.
#[test]
fn merges_form_fill_types_into_latest_kept_action() {
    let mut latest = create_action("latest", 1, now(), ActionType::FormFillContactInfo);
    latest.metadata = r#"{"form_fill_types":["ADDRESS"]}"#.to_string();
    let mut older = create_action(
        "older",
        1,
        now() - seconds(6),
        ActionType::FormFillContactInfo,
    );
    older.metadata = r#"{"form_fill_types":["PHONE"]}"#.to_string();
    let mut older_dup = create_action(
        "older_dup",
        1,
        now() - seconds(8),
        ActionType::FormFillContactInfo,
    );
    older_dup.metadata = r#"{"form_fill_types":["EMAIL"]}"#.to_string();

    let result = group_critical_actions_by_visit_id(
        &[latest, older, older_dup],
        DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE,
    );

    assert_eq!(ids_for_visit(&result, 1), ["latest", "older"]);
    assert_eq!(
        result[&1][0].get_form_fill_types(),
        FormFillTypes::from_iter([FormFillType::Address])
    );
    assert_eq!(
        result[&1][1].get_form_fill_types(),
        FormFillTypes::from_iter([FormFillType::Phone, FormFillType::Email])
    );
}

/// Attributes are kept when only the dropped duplicate has them.
#[test]
fn merges_form_fill_types_into_kept_action_without_types() {
    let latest = create_action("latest", 1, now(), ActionType::FormFillContactInfo);
    let mut dup = create_action(
        "dup",
        1,
        now() - seconds(1),
        ActionType::FormFillContactInfo,
    );
    dup.metadata = r#"{"form_fill_types":["NAME"]}"#.to_string();

    let result =
        group_critical_actions_by_visit_id(&[latest, dup], DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE);

    assert_eq!(ids_for_visit(&result, 1), ["latest"]);
    assert_eq!(
        result[&1][0].get_form_fill_types(),
        FormFillTypes::from_iter([FormFillType::Name])
    );
}

/// Legacy `FormFill` duplicates are dropped as before, without touching the
/// kept action's metadata.
#[test]
fn does_not_merge_metadata_of_legacy_form_fills() {
    let mut latest = create_action("latest", 1, now(), ActionType::FormFill);
    latest.metadata = r#"{"filled_types":["NAME_FULL"]}"#.to_string();
    let mut dup = create_action("dup", 1, now() - seconds(1), ActionType::FormFill);
    dup.metadata = r#"{"form_fill_types":["ADDRESS"]}"#.to_string();

    let result = group_critical_actions_by_visit_id(
        &[latest.clone(), dup],
        DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE,
    );

    assert_eq!(ids_for_visit(&result, 1), ["latest"]);
    assert_eq!(result[&1][0].metadata, latest.metadata);
}

#[test]
fn does_not_merge_distinct_web_mcp_tools_within_tolerance() {
    let mut first = create_action("book_hotel", 1, now(), ActionType::WebMcpTool);
    first.metadata = r#"{"tool_name":"book_hotel","tool_title":"Book hotel room"}"#.to_string();
    let mut second = create_action(
        "search_flights",
        1,
        now() - seconds(2),
        ActionType::WebMcpTool,
    );
    second.metadata = r#"{"tool_name":"search_flights","tool_title":"Search flights"}"#.to_string();
    let mut title_only = create_action(
        "check_weather",
        1,
        now() - seconds(3),
        ActionType::WebMcpTool,
    );
    title_only.metadata = r#"{"tool_title":"Check weather"}"#.to_string();
    let no_metadata = create_action("no_metadata", 1, now() - seconds(4), ActionType::WebMcpTool);

    let result = group_critical_actions_by_visit_id(
        &[first, second, title_only, no_metadata],
        DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE,
    );

    assert_eq!(
        ids_for_visit(&result, 1),
        [
            "book_hotel",
            "search_flights",
            "check_weather",
            "no_metadata"
        ]
    );
}

#[test]
fn merges_same_web_mcp_tool_within_tolerance() {
    let mut latest = create_action("latest", 1, now(), ActionType::WebMcpTool);
    latest.metadata = r#"{"tool_name":"search_flights","tool_title":"Search"}"#.to_string();
    let mut dup = create_action("dup", 1, now() - seconds(2), ActionType::WebMcpTool);
    dup.metadata = r#"{"tool_name":"search_flights","tool_title":"Search"}"#.to_string();
    let mut outside = create_action("outside", 1, now() - seconds(6), ActionType::WebMcpTool);
    outside.metadata = r#"{"tool_name":"search_flights"}"#.to_string();

    let result = group_critical_actions_by_visit_id(
        &[latest, dup, outside],
        DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE,
    );

    assert_eq!(ids_for_visit(&result, 1), ["latest", "outside"]);
}
