// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/policy_loader_command_line.{h,cc}`.

use chromium_base::command_line::CommandLine;
use chromium_base::value::{Dict, JsonOptions, Value};
use components_policy_s1::policy_namespace::{PolicyDomain, PolicyNamespace};
use components_policy_s1::policy_switches::switches;
use components_policy_s2::policy_types::{PolicyLevel, PolicyScope, PolicySource};
use components_policy_s4::policy_bundle::{PolicyBundle, PolicyMapOps};

/// The part of `PolicyMap` that `PolicyBundle::LoadFrom` uses: it stores each
/// policy of `dict` with the given level, scope and source.
pub trait PolicyMapLoad: PolicyMapOps {
    /// `PolicyMap::LoadFrom(dict, level, scope, source)`.
    fn load_from(
        &mut self,
        dict: &Dict,
        level: PolicyLevel,
        scope: PolicyScope,
        source: PolicySource,
    );
}

/// Loads policy value from command line switch for development and testing
/// purposes. It can be only used with strict limitation. For example, on
/// Android, the device must be rooted.
pub struct PolicyLoaderCommandLine<'a> {
    command_line: &'a CommandLine,
}

impl<'a> PolicyLoaderCommandLine<'a> {
    /// The command line is borrowed for as long as the loader lives, as the
    /// C++ `raw_ref` does.
    pub fn new(command_line: &'a CommandLine) -> Self {
        Self { command_line }
    }

    /// `Load()`. Returns an empty bundle when the switch is missing, is not
    /// valid JSON, or is not a dictionary.
    pub fn load<M: PolicyMapLoad>(&self) -> PolicyBundle<M> {
        let mut bundle = PolicyBundle::<M>::new();
        if !self.command_line.has_switch(switches::CHROME_POLICY) {
            return bundle;
        }
        let options = JsonOptions {
            trailing_commas: true,
            ..JsonOptions::default()
        };
        let policies = match Value::from_json_with(
            self.command_line.switch_value(switches::CHROME_POLICY),
            options,
        ) {
            Some(policies) => policies,
            // VLOG(1): "Command line policy error".
            None => return bundle,
        };
        let Some(dict) = policies.as_dict() else {
            // VLOG(1): "Command line policy is not a dictionary".
            return bundle;
        };
        bundle
            .get_mut(&PolicyNamespace::new(PolicyDomain::Chrome, ""))
            .load_from(
                dict,
                PolicyLevel::Mandatory,
                PolicyScope::Machine,
                PolicySource::CommandLine,
            );
        bundle
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A policy map that records the level, scope and source of each entry.
    #[derive(Clone, Debug, Default, PartialEq)]
    struct FakeMap {
        entries: BTreeMap<String, (Value, PolicyLevel, PolicyScope, PolicySource)>,
    }

    impl PolicyMapOps for FakeMap {
        fn is_empty(&self) -> bool {
            self.entries.is_empty()
        }
        fn merge_from(&mut self, other: &Self) {
            for (key, entry) in &other.entries {
                self.entries.insert(key.clone(), entry.clone());
            }
        }
        fn equals(&self, other: &Self) -> bool {
            self == other
        }
    }

    impl PolicyMapLoad for FakeMap {
        fn load_from(
            &mut self,
            dict: &Dict,
            level: PolicyLevel,
            scope: PolicyScope,
            source: PolicySource,
        ) {
            for (key, value) in dict {
                self.entries
                    .insert(key.clone(), (value.clone(), level, scope, source));
            }
        }
    }

    fn chrome_ns() -> PolicyNamespace {
        PolicyNamespace::new(PolicyDomain::Chrome, "")
    }

    fn load_with_switch(policies: Option<&str>) -> PolicyBundle<FakeMap> {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        if let Some(policies) = policies {
            command_line.append_switch(switches::CHROME_POLICY, policies);
        }
        PolicyLoaderCommandLine::new(&command_line).load::<FakeMap>()
    }

    fn assert_empty(bundle: &PolicyBundle<FakeMap>) {
        assert!(bundle.get(&chrome_ns()).entries.is_empty());
    }

    #[test]
    fn no_switch() {
        assert_empty(&load_with_switch(None));
    }

    #[test]
    fn invalid_switch() {
        assert_empty(&load_with_switch(Some("a")));
        assert_empty(&load_with_switch(Some("a:b")));
        assert_empty(&load_with_switch(Some("[a]")));
    }

    #[test]
    fn parse_switch_value() {
        let bundle = load_with_switch(Some(
            r#"{
    "int_policy": 42,
    "string_policy": "string",
    "bool_policy": true,
    "list_policy": [1,2],
    "dict_policy": {"k1":1, "k2": {"k3":true}}
  }"#,
        ));
        let map = bundle.get(&chrome_ns());
        let expected = [
            ("int_policy", "42"),
            ("string_policy", "\"string\""),
            ("bool_policy", "true"),
            ("list_policy", "[1,2]"),
            ("dict_policy", r#"{"k1":1,"k2":{"k3":true}}"#),
        ];
        assert_eq!(map.entries.len(), expected.len());
        for (name, json) in expected {
            let (value, level, scope, source) = map
                .entries
                .get(name)
                .unwrap_or_else(|| panic!("missing policy {name}"));
            assert_eq!(Some(value.clone()), Value::from_json(json), "{name}");
            assert_eq!(*level, PolicyLevel::Mandatory);
            assert_eq!(*scope, PolicyScope::Machine);
            assert_eq!(*source, PolicySource::CommandLine);
        }
    }
}
