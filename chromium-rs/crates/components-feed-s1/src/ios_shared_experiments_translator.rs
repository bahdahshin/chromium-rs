// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/ios_shared_experiments_translator.{h,cc}`.
//!
//! The header is in no crate, and only the types and the one function that
//! `protocol_translator` uses are needed. They are ported here.

use std::collections::BTreeMap;

use chromium_proto::components::feed::core::proto::v2::wire::chrome_feed_response_metadata::Experiment;

/// `ExperimentGroup`: one group of a trial.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExperimentGroup {
    pub name: String,
    pub experiment_id: i32,
}

/// `Experiments`: trial names, each with its groups, as sent by the server.
pub type Experiments = BTreeMap<String, Vec<ExperimentGroup>>;

/// `base::StringToInt` as the C++ reads it, when the result is ignored: the
/// value that the parse reached is kept, also when the parse fails. The parse
/// stops at the first character that is not a digit, and the value saturates
/// at the bounds of `i32` on overflow.
fn string_to_int_keeping_partial_value(text: &str) -> i32 {
    let bytes = text.as_bytes();
    let mut begin = 0;
    while bytes
        .get(begin)
        .is_some_and(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\x0B' | b'\x0C' | b'\r'))
    {
        begin += 1;
    }
    let negative = bytes.get(begin) == Some(&b'-');
    if negative || bytes.get(begin) == Some(&b'+') {
        begin += 1;
    }
    let mut value: i32 = 0;
    for &digit in bytes.get(begin..).unwrap_or_default() {
        if !digit.is_ascii_digit() {
            break;
        }
        let d = i32::from(digit - b'0');
        let next = if negative {
            value.checked_mul(10).and_then(|v| v.checked_sub(d))
        } else {
            value.checked_mul(10).and_then(|v| v.checked_add(d))
        };
        match next {
            Some(next) => value = next,
            None => return if negative { i32::MIN } else { i32::MAX },
        }
    }
    value
}

/// `TranslateExperiments`: the experiments of the response, or `None` when
/// there are none with both a trial name and a group name.
pub fn translate_experiments(wire_experiments: &[Experiment]) -> Option<Experiments> {
    // Set up the Experiments map that contains the trial -> list of groups.
    if wire_experiments.is_empty() {
        return None;
    }
    let mut e = Experiments::new();
    for exp in wire_experiments {
        if let (Some(trial_name), Some(group_name)) = (&exp.trial_name, &exp.group_name) {
            // Extract experiment in response that contains both trial and
            // group names.
            let mut group = ExperimentGroup {
                name: group_name.clone(),
                experiment_id: 0,
            };
            if let Some(experiment_id) = &exp.experiment_id {
                group.experiment_id = string_to_int_keeping_partial_value(experiment_id);
            }
            e.entry(trial_name.clone()).or_default().push(group);
        }
    }
    if e.is_empty() {
        return None;
    }
    Some(e)
}
