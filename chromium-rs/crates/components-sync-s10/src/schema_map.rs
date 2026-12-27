// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/policy/core/common/schema_map.h` and `.cc`.
//!
//! `PolicyMap` (`policy_map.h`) has no crate, so the methods of it that
//! [`SchemaMap::filter_bundle`] uses are the trait [`PolicyMapFilter`]. The
//! entries are addressed by name, in place of the C++ iterators. The C++
//! iterates the entries in key order, and this port does too.

use chromium_base::value::Value;
use components_policy_s1::policy_namespace::{PolicyDomain, PolicyNamespace, PolicyNamespaceList};
use components_policy_s3::schema::{Schema, SchemaOnErrorStrategy};
use components_policy_s4::policy_bundle::{PolicyBundle, PolicyMapOps};
use std::collections::BTreeMap;

/// `ComponentMap`: the schema of each component of a domain.
pub type ComponentMap = BTreeMap<String, Schema>;

/// `DomainMap`: the components of each domain.
pub type DomainMap = BTreeMap<PolicyDomain, ComponentMap>;

/// The methods of `PolicyMap` that `SchemaMap::FilterBundle` uses.
pub trait PolicyMapFilter: PolicyMapOps {
    /// `Clear()`: removes all the policies.
    fn clear(&mut self);
    /// `SetAllInvalid()`: marks every policy as invalid.
    fn set_all_invalid(&mut self);
    /// The names of the policies, in key order.
    fn names(&self) -> Vec<String>;
    /// `Entry::value_unsafe()` of the policy `name`, as a copy. `None` if the
    /// policy has no value.
    fn value(&self, name: &str) -> Option<Value>;
    /// `Entry::set_value()` of the policy `name`.
    fn set_value(&mut self, name: &str, value: Value);
    /// `EraseIt()` of the policy `name`.
    fn erase(&mut self, name: &str);
    /// `Entry::SetIgnored()` of the policy `name`.
    fn set_ignored(&mut self, name: &str);
    /// `Entry::SetInvalid()` of the policy `name`.
    fn set_invalid(&mut self, name: &str);
}

/// `SchemaMap`: the schemas of the components of each policy domain.
#[derive(Clone, Default)]
pub struct SchemaMap {
    map: DomainMap,
}

impl SchemaMap {
    /// `SchemaMap()`: an empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// `explicit SchemaMap(DomainMap map)`.
    pub fn with_domains(map: DomainMap) -> Self {
        Self { map }
    }

    /// `GetDomains()`.
    pub fn get_domains(&self) -> &DomainMap {
        &self.map
    }

    /// `GetComponents(domain)`: `None` if the domain has no entry, even an
    /// empty one is returned as `Some`.
    pub fn get_components(&self, domain: PolicyDomain) -> Option<&ComponentMap> {
        self.map.get(&domain)
    }

    /// `GetSchema(ns)`: `None` if there is no such component.
    pub fn get_schema(&self, ns: &PolicyNamespace) -> Option<&Schema> {
        self.get_components(ns.domain)
            .and_then(|map| map.get(&ns.component_id))
    }

    /// `FilterBundle(bundle, drop_invalid_component_policies)`.
    ///
    /// Removes all the policies in `bundle` that do not match the known
    /// schemas. Unknown components are dropped too. Unknown fields in component
    /// policies are removed. If `drop_invalid_component_policies` is true,
    /// invalid policies are removed. Otherwise they are only marked invalid.
    /// They are still filtered when they are read, and are shown in about:policy
    /// with an error.
    pub fn filter_bundle<M: PolicyMapFilter>(
        &self,
        bundle: &mut PolicyBundle<M>,
        drop_invalid_component_policies: bool,
    ) {
        for (ns, policy_map) in bundle.iter_mut() {
            // Chrome policies are not filtered, so that typos appear in
            // about:policy.
            if ns.domain == PolicyDomain::Chrome {
                continue;
            }

            let Some(schema) = self.get_schema(ns) else {
                policy_map.clear();
                continue;
            };

            if !schema.valid() {
                // Don't serve unknown policies.
                if drop_invalid_component_policies {
                    policy_map.clear();
                } else {
                    policy_map.set_all_invalid();
                }
                continue;
            }

            for name in policy_map.names() {
                let policy_schema = schema.get_property(&name);
                let value = policy_map.value(&name);
                let has_value = value.is_some();
                let mut is_valid = false;

                if let Some(value) = &value {
                    if policy_schema.validate(
                        value,
                        SchemaOnErrorStrategy::SchemaStrict,
                        None,
                        None,
                    ) {
                        is_valid = true;
                    } else {
                        let mut normalized = value.clone();
                        is_valid = policy_schema.normalize(
                            &mut normalized,
                            SchemaOnErrorStrategy::SchemaAllowUnknown,
                            None,
                            None,
                            None,
                        );
                        if is_valid {
                            policy_map.set_value(&name, normalized);
                        }
                    }
                }

                if drop_invalid_component_policies && (!has_value || !is_valid) {
                    policy_map.erase(&name);
                    continue;
                }
                if !has_value {
                    policy_map.set_ignored(&name);
                    continue;
                }
                if !is_valid {
                    policy_map.set_invalid(&name);
                }
            }
        }
    }

    /// `HasComponents()`: true if the map has at least one component of a domain
    /// other than the Chrome domain.
    pub fn has_components(&self) -> bool {
        self.map.iter().any(|(domain, component_map)| {
            *domain != PolicyDomain::Chrome && !component_map.is_empty()
        })
    }

    /// `GetChanges(older, removed, added)`: the namespaces that `older` has and
    /// this map does not are `removed`, and the namespaces that this map has
    /// and `older` does not are `added`. Both lists are cleared first.
    pub fn get_changes(
        &self,
        older: &SchemaMap,
        removed: &mut PolicyNamespaceList,
        added: &mut PolicyNamespaceList,
    ) {
        self.get_namespaces_not_in_other(older, added);
        older.get_namespaces_not_in_other(self, removed);
    }

    /// `GetNamespacesNotInOther`.
    fn get_namespaces_not_in_other(&self, other: &SchemaMap, list: &mut PolicyNamespaceList) {
        list.clear();
        for (domain, component_map) in &self.map {
            for component_id in component_map.keys() {
                let ns = PolicyNamespace::new(*domain, component_id);
                if other.get_schema(&ns).is_none() {
                    list.push(ns);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use std::collections::BTreeMap;

    use chromium_base::value::Value;
    use components_policy_s3::schema::{CompiledRegex, RegexEngine};

    use super::*;

    const TEST_SCHEMA: &str = r#"{
      "type": "object",
      "properties": {
        "string": { "type": "string" },
        "integer": { "type": "integer" },
        "boolean": { "type": "boolean" },
        "double": { "type": "number" },
        "list": {
          "type": "array",
          "items": { "type": "string" }
        },
        "object": {
          "type": "object",
          "properties": {
            "a": { "type": "string" },
            "b": { "type": "integer" }
          }
        }
      }
    }"#;

    /// The test schemas have no patterns, so no regular expression is compiled.
    struct NoRegex;

    impl RegexEngine for NoRegex {
        fn compile(&self, _pattern: &str) -> Result<Arc<dyn CompiledRegex>, String> {
            Err("the tests use no patterns".to_owned())
        }
    }

    fn create_test_schema() -> Schema {
        Schema::parse(TEST_SCHEMA, Arc::new(NoRegex)).expect("the test schema is valid")
    }

    fn create_test_map() -> SchemaMap {
        let schema = create_test_schema();
        let mut component_map = ComponentMap::new();
        component_map.insert("extension-1".to_owned(), schema.clone());
        component_map.insert("extension-2".to_owned(), schema);
        component_map.insert("legacy-extension".to_owned(), Schema::default());
        let mut domain_map = DomainMap::new();
        domain_map.insert(PolicyDomain::Extensions, component_map);
        SchemaMap::with_domains(domain_map)
    }

    #[test]
    fn empty() {
        let map = SchemaMap::new();
        assert!(map.get_domains().is_empty());
        assert!(map.get_components(PolicyDomain::Chrome).is_none());
        assert!(map.get_components(PolicyDomain::Extensions).is_none());
        assert!(map
            .get_schema(&PolicyNamespace::new(PolicyDomain::Chrome, ""))
            .is_none());
        assert!(!map.has_components());
    }

    #[test]
    fn has_components() {
        let map = SchemaMap::new();
        assert!(!map.has_components());

        // The Chrome schema does not count as a component.
        let mut component_map = ComponentMap::new();
        component_map.insert(String::new(), create_test_schema());
        let mut domain_map = DomainMap::new();
        domain_map.insert(PolicyDomain::Chrome, component_map.clone());
        let map = SchemaMap::with_domains(domain_map);
        assert!(!map.has_components());

        // An extension schema does.
        let mut domain_map = DomainMap::new();
        domain_map.insert(PolicyDomain::Extensions, component_map);
        let map = SchemaMap::with_domains(domain_map);
        assert!(map.has_components());
    }

    #[test]
    fn lookups() {
        let map = create_test_map();
        assert!(map.has_components());
        assert!(map
            .get_schema(&PolicyNamespace::new(PolicyDomain::Chrome, ""))
            .is_none());
        assert!(map
            .get_schema(&PolicyNamespace::new(PolicyDomain::Chrome, "extension-1"))
            .is_none());
        assert!(map
            .get_schema(&PolicyNamespace::new(
                PolicyDomain::Chrome,
                "legacy-extension"
            ))
            .is_none());
        assert!(map
            .get_schema(&PolicyNamespace::new(PolicyDomain::Extensions, ""))
            .is_none());
        assert!(map
            .get_schema(&PolicyNamespace::new(
                PolicyDomain::Extensions,
                "extension-3"
            ))
            .is_none());

        let schema = map
            .get_schema(&PolicyNamespace::new(
                PolicyDomain::Extensions,
                "extension-1",
            ))
            .expect("extension-1 is registered");
        assert!(schema.valid());

        let schema = map
            .get_schema(&PolicyNamespace::new(
                PolicyDomain::Extensions,
                "legacy-extension",
            ))
            .expect("legacy-extension is registered");
        assert!(!schema.valid());
    }

    #[test]
    fn get_changes() {
        let mut domain_map = DomainMap::new();
        domain_map
            .entry(PolicyDomain::Chrome)
            .or_default()
            .insert(String::new(), Schema::default());
        let older = SchemaMap::with_domains(domain_map);

        let mut removed = PolicyNamespaceList::new();
        let mut added = PolicyNamespaceList::new();
        let mut domain_map = DomainMap::new();
        domain_map
            .entry(PolicyDomain::Chrome)
            .or_default()
            .insert(String::new(), Schema::default());
        let newer = SchemaMap::with_domains(domain_map);
        newer.get_changes(&older, &mut removed, &mut added);
        assert!(removed.is_empty());
        assert!(added.is_empty());

        let mut domain_map = DomainMap::new();
        domain_map
            .entry(PolicyDomain::Chrome)
            .or_default()
            .insert(String::new(), Schema::default());
        domain_map
            .entry(PolicyDomain::Extensions)
            .or_default()
            .insert("xyz".to_owned(), Schema::default());
        let newer = SchemaMap::with_domains(domain_map);
        newer.get_changes(&older, &mut removed, &mut added);
        assert!(removed.is_empty());
        assert_eq!(
            added,
            vec![PolicyNamespace::new(PolicyDomain::Extensions, "xyz")]
        );

        let older = newer;
        let mut domain_map = DomainMap::new();
        domain_map
            .entry(PolicyDomain::Extensions)
            .or_default()
            .insert("abc".to_owned(), Schema::default());
        let newer = SchemaMap::with_domains(domain_map);
        newer.get_changes(&older, &mut removed, &mut added);
        assert_eq!(
            removed,
            vec![
                PolicyNamespace::new(PolicyDomain::Chrome, ""),
                PolicyNamespace::new(PolicyDomain::Extensions, "xyz"),
            ]
        );
        assert_eq!(
            added,
            vec![PolicyNamespace::new(PolicyDomain::Extensions, "abc")]
        );
    }

    /// A policy map with the state of each entry, in place of `PolicyMap`.
    #[derive(Clone, Debug, Default, PartialEq)]
    struct FakePolicyMap {
        /// The value and whether the entry is ignored or invalid.
        entries: BTreeMap<String, (Option<Value>, Flags)>,
        all_invalid: bool,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct Flags {
        ignored: bool,
        invalid: bool,
    }

    impl PolicyMapOps for FakePolicyMap {
        fn is_empty(&self) -> bool {
            self.entries.is_empty()
        }

        fn merge_from(&mut self, other: &Self) {
            for (name, entry) in &other.entries {
                self.entries.insert(name.clone(), entry.clone());
            }
        }

        fn equals(&self, other: &Self) -> bool {
            self == other
        }
    }

    impl PolicyMapFilter for FakePolicyMap {
        fn clear(&mut self) {
            self.entries.clear();
        }

        fn set_all_invalid(&mut self) {
            self.all_invalid = true;
        }

        fn names(&self) -> Vec<String> {
            self.entries.keys().cloned().collect()
        }

        fn value(&self, name: &str) -> Option<Value> {
            self.entries.get(name).and_then(|(value, _)| value.clone())
        }

        fn set_value(&mut self, name: &str, value: Value) {
            if let Some(entry) = self.entries.get_mut(name) {
                entry.0 = Some(value);
            }
        }

        fn erase(&mut self, name: &str) {
            self.entries.remove(name);
        }

        fn set_ignored(&mut self, name: &str) {
            if let Some(entry) = self.entries.get_mut(name) {
                entry.1.ignored = true;
            }
        }

        fn set_invalid(&mut self, name: &str) {
            if let Some(entry) = self.entries.get_mut(name) {
                entry.1.invalid = true;
            }
        }
    }

    fn fake_entry(value: Value) -> (Option<Value>, Flags) {
        (Some(value), Flags::default())
    }

    #[test]
    fn filter_bundle_drops_or_marks_invalid_policies() {
        let mut component_map = ComponentMap::new();
        component_map.insert("extension-1".to_owned(), create_test_schema());
        component_map.insert("legacy-extension".to_owned(), Schema::default());
        let mut domain_map = DomainMap::new();
        domain_map.insert(PolicyDomain::Extensions, component_map);
        let map = SchemaMap::with_domains(domain_map);

        let extension_1 = PolicyNamespace::new(PolicyDomain::Extensions, "extension-1");
        let legacy = PolicyNamespace::new(PolicyDomain::Extensions, "legacy-extension");
        let unknown = PolicyNamespace::new(PolicyDomain::Extensions, "unknown");
        let chrome = PolicyNamespace::new(PolicyDomain::Chrome, "");

        let build_bundle = || {
            let mut bundle: PolicyBundle<FakePolicyMap> = PolicyBundle::new();
            let policies = bundle.get_mut(&extension_1);
            policies.entries.insert(
                "string".to_owned(),
                fake_entry(Value::String("text".to_owned())),
            );
            policies.entries.insert(
                "integer".to_owned(),
                fake_entry(Value::String("no".to_owned())),
            );
            bundle.get_mut(&legacy).entries.insert(
                "string".to_owned(),
                fake_entry(Value::String("x".to_owned())),
            );
            bundle.get_mut(&unknown).entries.insert(
                "string".to_owned(),
                fake_entry(Value::String("x".to_owned())),
            );
            bundle
                .get_mut(&chrome)
                .entries
                .insert("anything".to_owned(), fake_entry(Value::Int(1)));
            bundle
        };

        // Dropping invalid policies: the bad value and the unknown component go.
        let mut bundle = build_bundle();
        map.filter_bundle(&mut bundle, true);
        let filtered_extension = bundle.get(&extension_1);
        assert_eq!(
            filtered_extension.entries.keys().collect::<Vec<_>>(),
            vec!["string"]
        );
        assert_eq!(
            filtered_extension.entries["string"].0,
            Some(Value::String("text".to_owned()))
        );
        assert!(bundle.get(&legacy).entries.is_empty());
        assert!(bundle.get(&unknown).entries.is_empty());
        // Chrome policies are never filtered.
        assert!(bundle.get(&chrome).entries.contains_key("anything"));

        // Keeping invalid policies: the bad value is marked as invalid.
        let mut bundle = build_bundle();
        map.filter_bundle(&mut bundle, false);
        let filtered_extension = bundle.get(&extension_1);
        assert_eq!(filtered_extension.entries.len(), 2);
        assert!(!filtered_extension.entries["string"].1.invalid);
        assert!(filtered_extension.entries["integer"].1.invalid);
        assert!(bundle.get(&legacy).all_invalid);
        assert!(bundle.get(&unknown).entries.is_empty());
    }

    /// `FilterBundle` with `drop_invalid_component_policies` set to true, with the
    /// values of the C++ `FilterBundle` test. The C++ test compares whole bundles
    /// with `Equals`, which also compares the messages and the conflicts that
    /// `PolicyMap` keeps. The fake map keeps only the values, so only the values
    /// are compared here.
    #[test]
    fn filter_bundle_keeps_valid_values_and_drops_the_rest() {
        let mut component_map = ComponentMap::new();
        component_map.insert("abc".to_owned(), create_test_schema());
        let mut domain_map = DomainMap::new();
        domain_map.insert(PolicyDomain::Extensions, component_map);
        let map = SchemaMap::with_domains(domain_map);

        let chrome_ns = PolicyNamespace::new(PolicyDomain::Chrome, "");
        let extension_ns = PolicyNamespace::new(PolicyDomain::Extensions, "abc");
        let xyz_ns = PolicyNamespace::new(PolicyDomain::Extensions, "xyz");

        // An empty bundle stays empty.
        let mut bundle: PolicyBundle<FakePolicyMap> = PolicyBundle::new();
        map.filter_bundle(&mut bundle, true);
        assert!(bundle.equals(&PolicyBundle::new()));

        // The Chrome namespace is not filtered. Unknown components are filtered
        // out.
        let mut expected: PolicyBundle<FakePolicyMap> = PolicyBundle::new();
        expected.get_mut(&chrome_ns).entries.insert(
            "ChromePolicy".to_owned(),
            fake_entry(Value::String("value".to_owned())),
        );
        let mut bundle = expected.clone_bundle();
        bundle.get_mut(&xyz_ns).entries.insert(
            "AnotherExtensionPolicy".to_owned(),
            fake_entry(Value::String("value".to_owned())),
        );
        map.filter_bundle(&mut bundle, true);
        assert!(bundle.equals(&expected));

        // Policies that match the schema are kept. Unknown policies of a known
        // component are removed.
        let policies = expected.get_mut(&extension_ns);
        policies.entries.insert(
            "list".to_owned(),
            fake_entry(Value::List(vec![
                Value::String("a".to_owned()),
                Value::String("b".to_owned()),
            ])),
        );
        policies
            .entries
            .insert("boolean".to_owned(), fake_entry(Value::Bool(true)));
        policies
            .entries
            .insert("integer".to_owned(), fake_entry(Value::Int(1)));
        policies
            .entries
            .insert("double".to_owned(), fake_entry(Value::Double(1.2)));
        policies.entries.insert(
            "object".to_owned(),
            fake_entry(Value::Dict(BTreeMap::from([
                ("a".to_owned(), Value::String("b".to_owned())),
                ("b".to_owned(), Value::Int(2)),
            ]))),
        );
        policies.entries.insert(
            "string".to_owned(),
            fake_entry(Value::String("value".to_owned())),
        );
        let mut bundle = expected.clone_bundle();
        bundle.get_mut(&extension_ns).entries.insert(
            "Unexpected".to_owned(),
            fake_entry(Value::String("to-be-removed".to_owned())),
        );
        map.filter_bundle(&mut bundle, true);
        assert!(bundle.equals(&expected));

        // Mismatched types are removed, and so is a policy without a value.
        let mut bundle: PolicyBundle<FakePolicyMap> = PolicyBundle::new();
        let bad = bundle.get_mut(&extension_ns);
        for (name, value) in [
            ("list", Value::Bool(false)),
            ("boolean", Value::Int(0)),
            ("integer", Value::Bool(false)),
            ("null", Value::Bool(false)),
            ("double", Value::Bool(false)),
            ("object", Value::Bool(false)),
        ] {
            bad.entries.insert(name.to_owned(), fake_entry(value));
        }
        bad.entries
            .insert("string".to_owned(), (None, Flags::default()));
        map.filter_bundle(&mut bundle, true);
        assert!(bundle.equals(&PolicyBundle::new()));
    }
}
