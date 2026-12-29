// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The field trial parameters that the variations code reads with
//! `base::GetFieldTrialParamValue`. The C++ keeps them in `FieldTrialList`,
//! which is global. They are per thread here, as the process state is.

use std::cell::RefCell;
use std::collections::BTreeMap;

thread_local! {
    static PARAMS: RefCell<BTreeMap<(String, String), String>> =
        const { RefCell::new(BTreeMap::new()) };
}

/// Sets a parameter of a field trial on this thread.
pub fn set_field_trial_param(trial: &str, param: &str, value: &str) {
    PARAMS.with(|params| {
        params
            .borrow_mut()
            .insert((trial.to_owned(), param.to_owned()), value.to_owned());
    });
}

/// `base::GetFieldTrialParamValue`: the value of the parameter, or the empty
/// string when the trial or the parameter is not set.
pub fn get_field_trial_param_value(trial: &str, param: &str) -> String {
    PARAMS.with(|params| {
        params
            .borrow()
            .get(&(trial.to_owned(), param.to_owned()))
            .cloned()
            .unwrap_or_default()
    })
}
