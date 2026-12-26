// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/input_context.{h,cc}`.
//!
//! `InputContext` is `base::RefCounted` in C++. Callers that share it wrap
//! it in `Rc`.

use std::collections::{BTreeMap, BTreeSet};

use chromium_base::value::Value;
use components_segmentation_platform_s1::public::types::processed_value::ProcessedValue;

/// `segmentation_platform::InputContext`.
#[derive(Clone, Debug, Default)]
pub struct InputContext {
    /// Params that feed the model, the SQL queries or the input delegates.
    pub metadata_args: BTreeMap<String, ProcessedValue>,
}

impl InputContext {
    /// `GetMetadataArgument`: the value of `arg_name`, if there is one.
    pub fn get_metadata_argument(&self, arg_name: &str) -> Option<ProcessedValue> {
        self.metadata_args.get(arg_name).cloned()
    }

    /// `ToDebugValue`: a dictionary of each argument's debug value.
    pub fn to_debug_value(&self) -> Value {
        let dict = self
            .metadata_args
            .iter()
            .map(|(name, value)| (name.clone(), value.to_debug_value()))
            .collect();
        Value::Dict(dict)
    }
}

impl std::fmt::Display for InputContext {
    /// `operator<<`: writes `ToDebugValue()` as JSON.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_debug_value().to_json())
    }
}

/// `segmentation_platform::InputContextKeysCallback`.
pub type InputContextKeysCallback = Box<dyn FnOnce(BTreeSet<String>)>;
