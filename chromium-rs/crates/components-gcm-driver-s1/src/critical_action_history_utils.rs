// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/critical_actions/core/browser/critical_action_history_utils.h`
//! and `.cc`.
//!
//! The grouping works on the entries that `critical_action_types` makes. The
//! `base::JSONReader` of the tool key is `chromium_base::value::Value::from_json`.

use std::collections::HashMap;

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::Value;
use components_critical_actions_s1::critical_action_types::{
    is_granular_form_fill, ActionType, CriticalActionEntry,
};

/// Critical actions keyed by the History visit ID they were performed on. Within
/// each visit, actions keep the order returned by the database (latest first).
pub type CriticalActionsByVisitId = HashMap<i64, Vec<CriticalActionEntry>>;

/// Default tolerance used to merge duplicate logs of the same event: 5 seconds,
/// enough for the latency between the Actor and Chrome side logs of one event,
/// and small enough to keep separate events apart.
pub const DEFAULT_CRITICAL_ACTION_DEDUP_TOLERANCE: TimeDelta = TimeDelta::from_secs(5);

/// The WebMCP metadata keys that identify a tool.
const WEB_MCP_TOOL_NAME_KEY: &str = "tool_name";
const WEB_MCP_TOOL_TITLE_KEY: &str = "tool_title";

/// Extracts a tool identifier from WebMCP tool metadata, so that distinct tools
/// are not deduplicated against each other within the tolerance window.
fn get_web_mcp_tool_key(action: &CriticalActionEntry) -> String {
    if action.action_type != ActionType::WebMcpTool || action.metadata.is_empty() {
        return String::new();
    }
    let Some(Value::Dict(parsed)) = Value::from_json(&action.metadata) else {
        return String::new();
    };
    for key in [WEB_MCP_TOOL_NAME_KEY, WEB_MCP_TOOL_TITLE_KEY] {
        if let Some(value) = parsed
            .get(key)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
        {
            return value.to_string();
        }
    }
    String::new()
}

/// The key of a group of duplicates. The strings borrow from the raw actions,
/// which outlive the grouping.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ActionGroupKey<'a> {
    conversation_id: &'a str,
    actor_task_id: &'a str,
    visit_id: i64,
    action_type: ActionType,
    web_mcp_tool_name: String,
}

/// The state of a group: the time of the last kept action, and where that action
/// is in its visit.
#[derive(Clone, Copy, Debug)]
struct GroupState {
    latest_time: Time,
    /// Index of the kept action in the visit's list.
    index: usize,
}

/// Deduplicates `raw_actions` and groups them by `visit_id`.
///
/// Two actions are duplicates if they share the conversation ID, actor task ID,
/// visit ID and action type, and the older one falls within `dedup_tolerance` of
/// the most recently kept one. WebMCP tool entries must also match on the tool
/// name, or the title if there is no name. Actions of type
/// [`ActionType::Unknown`] are dropped. For granular form fill types, the form
/// fill attributes of each dropped duplicate are added to the kept action.
///
/// # Panics
///
/// Panics if `raw_actions` is not sorted by timestamp, latest first, as the
/// C++ `CHECK` requires.
pub fn group_critical_actions_by_visit_id(
    raw_actions: &[CriticalActionEntry],
    dedup_tolerance: TimeDelta,
) -> CriticalActionsByVisitId {
    assert!(
        raw_actions
            .windows(2)
            .all(|pair| pair[1].timestamp <= pair[0].timestamp),
        "raw actions must be sorted by timestamp, latest first"
    );

    let mut result = CriticalActionsByVisitId::new();
    if raw_actions.is_empty() {
        return result;
    }

    let mut groups: HashMap<ActionGroupKey<'_>, GroupState> = HashMap::new();
    for action in raw_actions {
        if action.action_type == ActionType::Unknown {
            continue;
        }
        let key = ActionGroupKey {
            conversation_id: &action.conversation_id,
            actor_task_id: &action.actor_task_id,
            visit_id: action.visit_id,
            action_type: action.action_type,
            web_mcp_tool_name: get_web_mcp_tool_key(action),
        };

        // The database returns actions latest first. A later action is a
        // duplicate if it is not older than the last kept action of its group,
        // less the tolerance.
        if let Some((latest_time, index)) = groups
            .get(&key)
            .map(|state| (state.latest_time, state.index))
        {
            if action.timestamp >= latest_time - dedup_tolerance {
                // A duplicate is dropped, but its granular form fill attributes
                // are kept on the kept action.
                if is_granular_form_fill(action.action_type) {
                    if let Some(kept) = result
                        .get_mut(&action.visit_id)
                        .and_then(|actions| actions.get_mut(index))
                    {
                        kept.add_form_fill_types(action.get_form_fill_types());
                    }
                }
                continue;
            }
        }

        // Remember where the action lands, so that later duplicates merge into it.
        let visit_actions = result.entry(action.visit_id).or_default();
        let index = visit_actions.len();
        visit_actions.push(action.clone());
        groups.insert(
            key,
            GroupState {
                latest_time: action.timestamp,
                index,
            },
        );
    }
    result
}

#[cfg(test)]
mod tests;
