// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/filter.h` and `.cc`: the filter that blocks or limits WebAuthn
//! requests, given as JSON in a feature parameter.
//!
//! The C++ keeps the current filter and the testing depth in process globals.
//! Here they are per thread, so tests on several threads do not share them.
//! The feature state is passed in as a `FeatureList`, because `base::FeatureList`
//! is not global here.
//!
//! The `FIDO_LOG` call of `MaybeInitialize` is left out.

use std::cell::{Cell, RefCell};

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::strings::{hex_encode, match_pattern};
use chromium_base::value::{Dict, JsonOptions, Value};

/// `device::fido_filter::Operation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// `MAKE_CREDENTIAL`, matched by the string "mc".
    MakeCredential,
    /// `GET_ASSERTION`, matched by the string "ga".
    GetAssertion,
}

/// `device::fido_filter::IDType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdType {
    /// `CREDENTIAL_ID`, matched by the string "cred".
    CredentialId,
    /// `USER_ID`, matched by the string "user".
    UserId,
}

/// `device::fido_filter::Action`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Action {
    /// `ALLOW`.
    Allow = 1,
    /// `NO_ATTESTATION`.
    NoAttestation = 2,
    /// `BLOCK`.
    Block = 3,
}

/// `ScopedFilterForTesting::PermitInvalidJSON`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermitInvalidJson {
    /// `kYes`.
    Yes,
}

/// `base::Feature` `kFilter`: "WebAuthenticationFilter", disabled by default.
const FILTER_FEATURE: Feature = Feature {
    name: "WebAuthenticationFilter",
    enabled_by_default: false,
};

/// `kFilterJSON`: the `json` parameter of `kFilter`.
const FILTER_JSON: FeatureParam<&'static str> = FeatureParam {
    feature: &FILTER_FEATURE,
    name: "json",
    default: "",
};

/// `JSON_ALLOW_TRAILING_COMMAS`, the only option that the filter JSON uses.
const FILTER_JSON_OPTIONS: JsonOptions = JsonOptions {
    trailing_commas: true,
    comments: false,
    newlines_in_strings: false,
    x_escapes: false,
};

/// One `filters` entry, after validation.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FilterStep {
    /// `operation`: a pattern for "mc" or "ga".
    operation: Option<String>,
    /// `rp_id`: patterns. Empty means any RP ID.
    rp_id: Vec<String>,
    /// `device`: a pattern for the device.
    device: Option<String>,
    /// `id_type`: a pattern for "cred" or "user".
    id_type: Option<String>,
    /// `id`: patterns for the hex encoding of the ID. Empty means any ID.
    id: Vec<String>,
    /// `id_min_size`.
    id_min_size: Option<usize>,
    /// `id_max_size`.
    id_max_size: Option<usize>,
    /// `action`.
    action: Action,
}

/// `IsString`: whether `value` is a string, possibly empty.
fn is_string(value: &Value) -> bool {
    matches!(value, Value::String(_))
}

/// `IsNonEmptyString`.
fn is_non_empty_string(value: &Value) -> bool {
    matches!(value, Value::String(text) if !text.is_empty())
}

/// `IsListOf`: whether `value` is a non-empty list whose elements all pass
/// `predicate`.
fn is_list_of(value: &Value, predicate: fn(&Value) -> bool) -> bool {
    match value {
        Value::List(contents) => !contents.is_empty() && contents.iter().all(predicate),
        _ => false,
    }
}

/// `GetStringOrListOfStrings`. The callers have checked the value already, so
/// anything that is not a string is read as an empty string, as `GetStr` does.
fn get_string_or_list_of_strings(value: &Value) -> Vec<String> {
    match value {
        Value::String(text) => vec![text.clone()],
        Value::List(contents) => contents
            .iter()
            .map(|elem| elem.as_str().unwrap_or("").to_owned())
            .collect(),
        _ => Vec::new(),
    }
}

/// Reads `json` as a dictionary, with trailing commas allowed, as
/// `JSONReader::ReadDict` does.
fn read_dict(json: &str) -> Option<Dict> {
    match Value::from_json_with(json, FILTER_JSON_OPTIONS) {
        Some(Value::Dict(dict)) => Some(dict),
        _ => None,
    }
}

/// `ParseJSON`: the steps of `json`, or `None` if the filter is not valid.
fn parse_json(json: &str) -> Option<Vec<FilterStep>> {
    let dict = read_dict(json)?;
    let filters = match dict.get("filters") {
        Some(Value::List(filters)) => filters,
        _ => return None,
    };
    let mut ret = Vec::new();
    for filter in filters {
        let Value::Dict(filter_dict) = filter else {
            return None;
        };
        // The keys that are extracted from the JSON.
        let mut operation = None;
        let mut rp_id = None;
        let mut device = None;
        let mut id_type = None;
        let mut id = None;
        let mut id_min_size = None;
        let mut id_max_size = None;
        let mut action = None;
        // Walk through all items, so that dictionaries with unknown keys are
        // rejected.
        for (key, value) in filter_dict {
            match key.as_str() {
                "operation" => operation = Some(value),
                "rp_id" => rp_id = Some(value),
                "device" => device = Some(value),
                "id_type" => id_type = Some(value),
                "id" => id = Some(value),
                "id_min_size" => id_min_size = Some(value),
                "id_max_size" => id_max_size = Some(value),
                "action" => action = Some(value),
                // Unknown keys are an error.
                _ => return None,
            }
        }
        let action = action?;
        if !is_non_empty_string(action)
            || operation.is_some_and(|v| !is_non_empty_string(v))
            || rp_id.is_some_and(|v| !is_non_empty_string(v) && !is_list_of(v, is_non_empty_string))
            || device.is_some_and(|v| !is_non_empty_string(v))
            || id_type.is_some_and(|v| !is_non_empty_string(v))
            || id.is_some_and(|v| !is_string(v) && !is_list_of(v, is_string))
            || id_min_size.is_some_and(|v| !matches!(v, Value::Int(_)))
            || id_max_size.is_some_and(|v| !matches!(v, Value::Int(_)))
        {
            return None;
        }
        if (id_min_size.is_some() || id_max_size.is_some() || id.is_some()) && id_type.is_none() {
            // If matches on the contents or size of an ID are given, then the
            // type must also be matched.
            return None;
        }
        if rp_id.is_none() && device.is_none() {
            // The filter is too broad. For safety this is disallowed, although
            // a wildcard can still be used explicitly.
            return None;
        }
        let action = match action.as_str() {
            Some("allow") => Action::Allow,
            Some("block") => Action::Block,
            Some("no-attestation") => Action::NoAttestation,
            _ => return None,
        };
        let mut step = FilterStep {
            operation: None,
            rp_id: Vec::new(),
            device: None,
            id_type: None,
            id: Vec::new(),
            id_min_size: None,
            id_max_size: None,
            action,
        };
        if let Some(v) = operation {
            step.operation = v.as_str().map(str::to_owned);
        }
        if let Some(v) = rp_id {
            step.rp_id = get_string_or_list_of_strings(v);
        }
        if let Some(v) = device {
            step.device = v.as_str().map(str::to_owned);
        }
        if let Some(v) = id_type {
            step.id_type = v.as_str().map(str::to_owned);
        }
        if let Some(v) = id {
            step.id = get_string_or_list_of_strings(v);
        }
        if let Some(v) = id_min_size {
            // `GetInt` and the negative check: a negative size is an error.
            let Value::Int(min_size) = v else {
                return None;
            };
            step.id_min_size = Some(usize::try_from(*min_size).ok()?);
        }
        if let Some(v) = id_max_size {
            let Value::Int(max_size) = v else {
                return None;
            };
            step.id_max_size = Some(usize::try_from(*max_size).ok()?);
        }
        ret.push(step);
    }
    Some(ret)
}

/// `OperationToString`.
fn operation_to_string(op: Operation) -> &'static str {
    match op {
        Operation::MakeCredential => "mc",
        Operation::GetAssertion => "ga",
    }
}

/// `IDTypeToString`.
fn id_type_to_string(id_type: IdType) -> &'static str {
    match id_type {
        IdType::CredentialId => "cred",
        IdType::UserId => "user",
    }
}

/// The filter that is in effect on this thread: `CurrentFilter`.
#[derive(Default)]
struct CurrentFilter {
    /// `steps`: `None` when there is no filter, or the filter is not valid.
    steps: Option<Vec<FilterStep>>,
    /// `json`: the JSON that `steps` was parsed from, if any.
    json: Option<String>,
}

thread_local! {
    /// `GetCurrentFilter()`.
    static CURRENT_FILTER: RefCell<CurrentFilter> = RefCell::new(CurrentFilter::default());
    /// `g_testing_depth`: the number of `ScopedFilterForTesting` objects alive.
    static TESTING_DEPTH: Cell<usize> = const { Cell::new(0) };
}

/// `MaybeParseFilter`: makes `json` the current filter. Returns whether it is
/// valid. An empty `json` clears the filter.
fn maybe_parse_filter(json: &str) -> bool {
    CURRENT_FILTER.with_borrow_mut(|current| {
        if current.json.as_deref() == Some(json) {
            return true;
        }
        if json.is_empty() {
            current.steps = None;
            current.json = Some(String::new());
            return true;
        }
        current.steps = parse_json(json);
        if current.steps.is_none() {
            current.json = None;
            return false;
        }
        current.json = Some(json.to_owned());
        true
    })
}

/// `MaybeInitialize`: reads the filter from the `WebAuthenticationFilter`
/// feature in `features`. An invalid filter fails open: no filter is applied.
/// Does nothing while a `ScopedFilterForTesting` is alive on this thread.
pub fn maybe_initialize(features: &FeatureList) {
    if TESTING_DEPTH.get() != 0 {
        return;
    }
    let json = FILTER_JSON.get_string(features);
    // A failed parse is logged in C++ (`FIDO_LOG`), and the filter stays unset.
    let _ = maybe_parse_filter(&json);
}

/// `device::fido_filter::Evaluate`: the action for a request. The first step
/// that matches decides. With no matching step, the request is allowed.
pub fn evaluate(
    op: Operation,
    rp_id: &str,
    device: Option<&str>,
    id: Option<(IdType, &[u8])>,
) -> Action {
    CURRENT_FILTER.with_borrow(|current| {
        let Some(steps) = &current.steps else {
            return Action::Allow;
        };
        let id_hex = id.map(|(_, bytes)| hex_encode(bytes));
        let op_str = operation_to_string(op);
        for filter in steps {
            let matches = filter
                .operation
                .as_deref()
                .is_none_or(|pattern| match_pattern(op_str, pattern))
                && (filter.rp_id.is_empty()
                    || filter
                        .rp_id
                        .iter()
                        .any(|pattern| match_pattern(rp_id, pattern)))
                && filter
                    .device
                    .as_deref()
                    .is_none_or(|pattern| match_pattern(device.unwrap_or(""), pattern))
                && filter.id_type.as_deref().is_none_or(|pattern| {
                    id.is_some_and(|(id_type, _)| {
                        match_pattern(id_type_to_string(id_type), pattern)
                    })
                })
                && filter
                    .id_min_size
                    .is_none_or(|min| id.is_some_and(|(_, bytes)| min <= bytes.len()))
                && filter
                    .id_max_size
                    .is_none_or(|max| id.is_some_and(|(_, bytes)| max >= bytes.len()))
                && (filter.id.is_empty()
                    || id_hex.as_deref().is_some_and(|hex| {
                        filter.id.iter().any(|pattern| match_pattern(hex, pattern))
                    }));
            if matches {
                return filter.action;
            }
        }
        Action::Allow
    })
}

/// `device::fido_filter::ScopedFilterForTesting`: makes a filter the current
/// one while this value lives, and restores the previous one when it is dropped.
#[must_use]
pub struct ScopedFilterForTesting {
    /// `previous_json_`: the JSON that was current before this object.
    previous_json: Option<String>,
}

impl ScopedFilterForTesting {
    /// `ScopedFilterForTesting(std::string_view json)`.
    ///
    /// # Panics
    ///
    /// Panics if `json` is not a valid filter, as the C++ `CHECK` does.
    pub fn new(json: &str) -> Self {
        let previous_json = CURRENT_FILTER.with_borrow(|current| current.json.clone());
        let depth = TESTING_DEPTH.get().wrapping_add(1);
        TESTING_DEPTH.set(depth);
        assert!(depth != 0, "too many ScopedFilterForTesting objects");
        assert!(maybe_parse_filter(json), "invalid filter: {json}");
        Self { previous_json }
    }

    /// `ScopedFilterForTesting(std::string_view json, PermitInvalidJSON)`: an
    /// invalid `json` is accepted, and then no filter applies.
    pub fn new_permitting_invalid_json(json: &str, _: PermitInvalidJson) -> Self {
        let previous_json = CURRENT_FILTER.with_borrow(|current| current.json.clone());
        let depth = TESTING_DEPTH.get().wrapping_add(1);
        TESTING_DEPTH.set(depth);
        assert!(depth != 0, "too many ScopedFilterForTesting objects");
        let _ = maybe_parse_filter(json);
        Self { previous_json }
    }
}

impl Drop for ScopedFilterForTesting {
    /// `~ScopedFilterForTesting`.
    ///
    /// # Panics
    ///
    /// Panics if the previous filter, which was valid when it was set, cannot
    /// be parsed again, as the C++ `CHECK` does.
    fn drop(&mut self) {
        CURRENT_FILTER.with_borrow_mut(|current| {
            current.steps = None;
            current.json = None;
        });
        TESTING_DEPTH.set(TESTING_DEPTH.get() - 1);
        if let Some(previous) = self.previous_json.take() {
            assert!(
                maybe_parse_filter(&previous),
                "the previous filter is not valid"
            );
        }
    }
}

/// `device::fido_filter::ParseForTesting`: checks that `json` is a dictionary
/// and makes it the current filter. Returns whether it is a valid filter.
///
/// # Panics
///
/// Panics if `json` is not a JSON dictionary, as the C++ `CHECK` does.
pub fn parse_for_testing(json: &str) -> bool {
    assert!(read_dict(json).is_some(), "not a JSON dictionary: {json}");
    maybe_parse_filter(json)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CRED_ID_BYTES: [u8; 4] = [1, 2, 3, 4];

    /// One case of `FidoFilter.Basic`: the filter, the operation, the RP ID,
    /// the device, the ID and the expected action.
    struct Case {
        filter: &'static str,
        op: Operation,
        rp_id: &'static str,
        device: Option<&'static str>,
        id: Option<(IdType, &'static [u8])>,
        expected: Action,
    }

    const MC: Operation = Operation::MakeCredential;
    const GA: Operation = Operation::GetAssertion;
    const CRED: Option<(IdType, &[u8])> = Some((IdType::CredentialId, &CRED_ID_BYTES));
    const EMPTY_CRED: Option<(IdType, &[u8])> = Some((IdType::CredentialId, &[]));

    #[test]
    fn basic() {
        let tests = [
            Case {
                filter: "",
                op: MC,
                rp_id: "example.com",
                device: None,
                id: None,
                expected: Action::Allow,
            },
            Case {
                filter: r#"{"filters": []}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: None,
                expected: Action::Allow,
            },
            Case {
                filter: r#"{"filters": [{
            "operation": "mc",
            "rp_id": "*",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: None,
                expected: Action::Block,
            },
            Case {
                filter: r#"{"filters": [{
            "operation": "m*",
            "rp_id": "*",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: None,
                expected: Action::Block,
            },
            Case {
                filter: r#"{"filters": [{
            "operation": "*",
            "rp_id": "*",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: None,
                expected: Action::Block,
            },
            Case {
                filter: r#"{"filters": [{
            "operation": "mc",
            "rp_id": "*",
            "action": "no-attestation",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: None,
                expected: Action::NoAttestation,
            },
            Case {
                filter: r#"{"filters": [{
            "rp_id": "example.com",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: None,
                expected: Action::Block,
            },
            Case {
                filter: r#"{"filters": [{
            "rp_id": "foo.com",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: None,
                expected: Action::Allow,
            },
            Case {
                filter: r#"{"filters": [{
            "device": "usb-1234:4321",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: Some("usb-1234:4321"),
                id: None,
                expected: Action::Block,
            },
            Case {
                filter: r#"{"filters": [{
            "device": "usb-1234:4321",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: Some("usb-0000:4321"),
                id: None,
                expected: Action::Allow,
            },
            Case {
                filter: r#"{"filters": [{
            "device": "usb-*",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: Some("usb-0000:4321"),
                id: None,
                expected: Action::Block,
            },
            Case {
                filter: r#"{"filters": [{
            "device": "usb-*",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: Some("usb-0000:4321"),
                id: None,
                expected: Action::Block,
            },
            Case {
                filter: r#"{"filters": [{
            "id_type": "cred",
            "rp_id": "*",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: CRED,
                expected: Action::Block,
            },
            Case {
                filter: r#"{"filters": [{
            "id_type": "user",
            "rp_id": "*",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: CRED,
                expected: Action::Allow,
            },
            Case {
                filter: r#"{"filters": [{
            "id_type": "cred",
            "id": "01*",
            "rp_id": "*",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: CRED,
                expected: Action::Block,
            },
            Case {
                filter: r#"{"filters": [{
            "id_type": "cred",
            "id": "01020304",
            "rp_id": "*",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: CRED,
                expected: Action::Block,
            },
            Case {
                filter: r#"{"filters": [{
            "id_type": "cred",
            "id_min_size": 4,
            "rp_id": "*",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: CRED,
                expected: Action::Block,
            },
            Case {
                filter: r#"{"filters": [{
            "id_type": "cred",
            "id_min_size": 8,
            "rp_id": "*",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: CRED,
                expected: Action::Allow,
            },
            Case {
                filter: r#"{"filters": [{
            "id_type": "cred",
            "id_min_size": 4,
            "id_max_size": 4,
            "rp_id": "*",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: CRED,
                expected: Action::Block,
            },
            // id fields can be empty, to match an empty ID.
            Case {
                filter: r#"{"filters": [{
            "operation": "mc",
            "rp_id": "*",
            "id_type": "cred",
            "id": "",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: None,
                id: EMPTY_CRED,
                expected: Action::Block,
            },
            // rp_id can be a list of strings, any of which may match.
            Case {
                filter: r#"{"filters": [{
            "operation": "mc",
            "rp_id": ["a.com", "b.com"],
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "a.com",
                device: None,
                id: None,
                expected: Action::Block,
            },
            Case {
                filter: r#"{"filters": [{
            "operation": "mc",
            "rp_id": ["a.com", "b.com"],
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "b.com",
                device: None,
                id: None,
                expected: Action::Block,
            },
            Case {
                filter: r#"{"filters": [{
            "operation": "mc",
            "rp_id": ["a.com", "b.com"],
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "c.com",
                device: None,
                id: None,
                expected: Action::Allow,
            },
            // id can be a list of strings, any of which may match.
            Case {
                filter: r#"{"filters": [{
            "operation": "mc",
            "rp_id": "*",
            "id_type": "cred",
            "id": ["01", "01020304", "05060708", ""],
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "a.com",
                device: None,
                id: CRED,
                expected: Action::Block,
            },
            // The two following cases test that a more specific filter can permit
            // something blocked by a later, more general, filter.
            Case {
                filter: r#"{"filters": [{
            "rp_id": "*",
            "device": "usb-1234:1234",
            "action": "allow",
          },{
            "rp_id": "*",
            "device": "usb-1234:*",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: Some("usb-1234:5678"),
                id: None,
                expected: Action::Block,
            },
            Case {
                filter: r#"{"filters": [{
            "rp_id": "*",
            "device": "usb-1234:1234",
            "action": "allow",
          },{
            "rp_id": "*",
            "device": "usb-1234:*",
            "action": "block",
          }]}"#,
                op: MC,
                rp_id: "example.com",
                device: Some("usb-1234:1234"),
                id: None,
                expected: Action::Allow,
            },
        ];
        for test in &tests {
            let _filter = ScopedFilterForTesting::new(test.filter);
            let result = evaluate(test.op, test.rp_id, test.device, test.id);
            assert_eq!(result, test.expected, "filter: {}", test.filter);
        }
    }

    #[test]
    fn invalid_filters() {
        let tests = [
            // Value has the wrong type.
            r#"{"filters": [{
        "operation": 8,
        "rp_id": "foo.com",
        "action": "block"
      }]}"#,
            // Missing action.
            r#"{"filters": [{
        "id_type": "cred",
        "id_min_size": 8
      }]}"#,
            // Unknown action.
            r#"{"filters": [{
        "id_type": "cred",
        "id_min_size": 8,
        "action": "foo"
      }]}"#,
            // Missing ID types
            r#"{"filters": [{
        "id_min_size": 8,
        "action": "block"
      }]}"#,
            r#"{"filters": [{
        "id_max_size": 8,
        "action": "block"
      }]}"#,
            r#"{"filters": [{
        "id": "112233",
        "action": "block"
      }]}"#,
            // Can't match everything.
            r#"{"filters": [{
        "operation": "mc",
        "action": "block"
      }]}"#,
            // Can't match everything.
            r#"{"filters": [{
        "operation": "ga",
        "action": "block"
      }]}"#,
            // Unknown keys are an error
            r#"{"filters": [{
        "operation": "ga",
        "rp_id": "foo.com",
        "action": "block",
        "unknown": "bar"
      }]}"#,
            // No string values except IDs can be empty.
            r#"{"filters": [{
        "operation": "ga",
        "rp_id": "",
        "action": "block",
      }]}"#,
            r#"{"filters": [{
        "operation": "ga",
        "rp_id": ["nonempty", ""],
        "action": "block",
      }]}"#,
            r#"{"filters": [{
        "operation": "ga",
        "rp_id": [],
        "action": "block",
      }]}"#,
            r#"{"filters": [{
        "operation": "ga",
        "rp_id": "*",
        "id": [],
        "action": "block",
      }]}"#,
        ];
        for test in tests {
            assert!(!parse_for_testing(test), "filter: {test}");
        }
    }

    #[test]
    fn invalid_json() {
        // Testing that nothing crashes, and that no filter applies.
        let _filter =
            ScopedFilterForTesting::new_permitting_invalid_json("nonsense", PermitInvalidJson::Yes);
        assert_eq!(evaluate(GA, "example.com", None, None), Action::Allow);
        assert_eq!(evaluate(MC, "example.com", None, None), Action::Allow);
    }

    #[test]
    fn match_pattern_wildcards() {
        assert!(match_pattern("", ""));
        assert!(match_pattern("", "*"));
        assert!(match_pattern("abc", "a*c"));
        assert!(match_pattern("abcabd", "*abd"));
        assert!(match_pattern("abc", "a?c"));
        assert!(!match_pattern("abc", "abd"));
        assert!(!match_pattern("", "a"));
        assert!(!match_pattern("ab", "a?c"));
        assert!(!match_pattern("ABC", "abc"));
    }

    #[test]
    fn match_pattern_question_mark_matches_zero_or_one_character() {
        // `?` matches zero or one character, as the C++ header documents.
        assert!(match_pattern("a", "a?"));
        assert!(match_pattern("ab", "a?"));
        assert!(match_pattern("ab", "a?b"));
        assert!(!match_pattern("abc", "a?"));
        assert!(match_pattern("ac", "a??c"));
        assert!(match_pattern("abc", "a??c"));
        assert!(!match_pattern("abbbc", "a??c"));
        // A character is a Unicode scalar value, not a byte.
        assert!(match_pattern("\u{e9}", "?"));
        assert!(match_pattern("\u{e9}b", "?\u{e9}b"));
    }

    #[test]
    fn match_pattern_backslash_escapes_wildcards() {
        assert!(match_pattern("a*", "a\\*"));
        assert!(!match_pattern("abc", "a\\*"));
        assert!(match_pattern("a?", "a\\?"));
        assert!(!match_pattern("a", "a\\?"));
        assert!(match_pattern("a\\", "a\\\\"));
    }
}
