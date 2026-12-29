// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `components/policy/core/common/policy_bundle.h` and `.cc`.
//!
//! `PolicyBundle` maps policy namespaces to policy maps. The C++ value type is
//! `PolicyMap`, which is in no slice. This module takes the few methods that
//! the bundle calls as the trait [`PolicyMapOps`], and the bundle is generic
//! over it. The C++ empty map that `Get()` returns for a missing namespace is
//! the `empty` field, so the reference lives as long as the bundle does.

use std::collections::BTreeMap;

use components_policy_s1::policy_namespace::{PolicyDomain, PolicyNamespace};

/// The methods of `PolicyMap` that `PolicyBundle` uses.
///
/// `Clone()` in C++ is [`Clone`] here. `Default()` is the empty map that the
/// C++ `GetEmptyPolicyMap()` returns.
pub trait PolicyMapOps: Clone + Default {
    /// `PolicyMap::empty()`: true if the map has no policies.
    fn is_empty(&self) -> bool;

    /// `PolicyMap::MergeFrom(other)`: merges `other` into `self`. Each policy
    /// in `self` is replaced only when `other` has a higher priority.
    fn merge_from(&mut self, other: &Self);

    /// `PolicyMap::Equals(other)`: true if both maps have the same policies
    /// with the same values.
    fn equals(&self, other: &Self) -> bool;
}

/// Maps policy namespaces to policy maps (`policy::PolicyBundle`).
///
/// Iteration is in the order of the namespaces, like the `std::map` of C++.
#[derive(Clone)]
pub struct PolicyBundle<M: PolicyMapOps> {
    policy_bundle: BTreeMap<PolicyNamespace, M>,
    /// The map that [`PolicyBundle::get`] returns for a namespace that is not
    /// in the bundle. It is always empty.
    empty: M,
}

impl<M: PolicyMapOps> Default for PolicyBundle<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: PolicyMapOps> PolicyBundle<M> {
    /// `PolicyBundle::PolicyBundle()`: an empty bundle.
    pub fn new() -> Self {
        Self {
            policy_bundle: BTreeMap::new(),
            empty: M::default(),
        }
    }

    /// `PolicyBundle::Get(ns)` (non-const): returns the map for `ns`, and
    /// creates an empty one if there is no entry for `ns` yet.
    ///
    /// The C++ DCHECK that the Chrome domain has an empty component ID is a
    /// debug assertion here.
    pub fn get_mut(&mut self, ns: &PolicyNamespace) -> &mut M {
        debug_assert!(ns.domain != PolicyDomain::Chrome || ns.component_id.is_empty());
        self.policy_bundle.entry(ns.clone()).or_default()
    }

    /// `PolicyBundle::Get(ns) const`: returns the map for `ns`, or a reference
    /// to the empty map if there is no entry for `ns`.
    pub fn get(&self, ns: &PolicyNamespace) -> &M {
        debug_assert!(ns.domain != PolicyDomain::Chrome || ns.component_id.is_empty());
        self.policy_bundle.get(ns).unwrap_or(&self.empty)
    }

    /// `PolicyBundle::Clone()`: a copy of the bundle, with copies of all maps.
    pub fn clone_bundle(&self) -> Self {
        self.clone()
    }

    /// `PolicyBundle::MergeFrom(other)`.
    ///
    /// The maps of the namespaces in both bundles are merged. The maps of the
    /// namespaces only in `other` are copied. The maps that are only in `self`
    /// are kept. The C++ DCHECK that `this != &other` cannot fail in Rust,
    /// because `self` is borrowed mutably and `other` shared.
    pub fn merge_from(&mut self, other: &Self) {
        for (ns, other_map) in &other.policy_bundle {
            match self.policy_bundle.get_mut(ns) {
                Some(map) => map.merge_from(other_map),
                None => {
                    self.policy_bundle.insert(ns.clone(), other_map.clone());
                }
            }
        }
    }

    /// `PolicyBundle::Equals(other)`.
    ///
    /// An entry with an empty map equals a missing entry, as in C++. The
    /// entries that are not empty are compared in order: same namespaces, and
    /// equal maps.
    pub fn equals(&self, other: &Self) -> bool {
        let mut this_entries = self.policy_bundle.iter().filter(|(_, m)| !m.is_empty());
        let mut other_entries = other.policy_bundle.iter().filter(|(_, m)| !m.is_empty());
        loop {
            match (this_entries.next(), other_entries.next()) {
                (None, None) => return true,
                (Some((ns_this, map_this)), Some((ns_other, map_other))) => {
                    if ns_this != ns_other || !map_this.equals(map_other) {
                        return false;
                    }
                }
                _ => return false,
            }
        }
    }

    /// `PolicyBundle::Clear()`: erases all the pairs.
    pub fn clear(&mut self) {
        self.policy_bundle.clear();
    }

    /// `PolicyBundle::begin()` and `end()`: the pairs in namespace order.
    pub fn iter(&self) -> impl Iterator<Item = (&PolicyNamespace, &M)> {
        self.policy_bundle.iter()
    }

    /// `PolicyBundle::begin()` and `end()` (non-const): the pairs in namespace
    /// order, with the maps that can be changed.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&PolicyNamespace, &mut M)> {
        self.policy_bundle.iter_mut()
    }

    /// True if the bundle has no pairs (`begin() == end()`).
    pub fn is_empty(&self) -> bool {
        self.policy_bundle.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test-only stand-in for `PolicyMap`, with a policy name, a level and
    /// scope, and an integer value for each policy. It is not `PolicyMap`.
    /// `merge_from` keeps the policies of `self` and adds the missing ones;
    /// the priority rules of `PolicyMap::MergeFrom` are not modelled here.
    #[derive(Clone, Debug, Default, PartialEq)]
    struct TestPolicyMap {
        entries: BTreeMap<String, (u8, u8, i64)>,
    }

    impl TestPolicyMap {
        fn set(&mut self, name: &str, level: u8, scope: u8, value: i64) {
            self.entries.insert(name.to_owned(), (level, scope, value));
        }
    }

    impl PolicyMapOps for TestPolicyMap {
        fn is_empty(&self) -> bool {
            self.entries.is_empty()
        }

        fn merge_from(&mut self, other: &Self) {
            for (name, entry) in &other.entries {
                self.entries.entry(name.clone()).or_insert(*entry);
            }
        }

        fn equals(&self, other: &Self) -> bool {
            self == other
        }
    }

    const POLICY_LEVEL_MANDATORY: u8 = 0;
    const POLICY_LEVEL_RECOMMENDED: u8 = 1;
    const POLICY_SCOPE_USER: u8 = 0;
    const POLICY_SCOPE_MACHINE: u8 = 1;

    const K_EXTENSION_0: &str = "extension-0";
    const K_EXTENSION_1: &str = "extension-1";
    const K_EXTENSION_2: &str = "extension-2";
    const K_POLICY_0: &str = "policy-0";

    fn chrome_ns() -> PolicyNamespace {
        PolicyNamespace::new(PolicyDomain::Chrome, "")
    }

    fn ext_ns(id: &str) -> PolicyNamespace {
        PolicyNamespace::new(PolicyDomain::Extensions, id)
    }

    /// `AddTestPolicies` of the C++ test, with the values of this stand-in.
    fn add_test_policies(policy: &mut TestPolicyMap) {
        policy.set(
            "mandatory-user",
            POLICY_LEVEL_MANDATORY,
            POLICY_SCOPE_USER,
            123,
        );
        policy.set(
            "mandatory-machine",
            POLICY_LEVEL_MANDATORY,
            POLICY_SCOPE_MACHINE,
            7,
        );
        policy.set(
            "recommended-user",
            POLICY_LEVEL_RECOMMENDED,
            POLICY_SCOPE_USER,
            1,
        );
        policy.set(
            "recommended-machine",
            POLICY_LEVEL_RECOMMENDED,
            POLICY_SCOPE_MACHINE,
            456,
        );
    }

    #[test]
    fn get() {
        let mut bundle: PolicyBundle<TestPolicyMap> = PolicyBundle::new();
        assert!(bundle.is_empty());

        add_test_policies(bundle.get_mut(&chrome_ns()));
        assert!(!bundle.is_empty());

        let mut policy = TestPolicyMap::default();
        add_test_policies(&mut policy);
        assert!(bundle.get(&chrome_ns()).equals(&policy));

        let mut it = bundle.iter();
        let (ns, map) = it.next().expect("one entry");
        assert_eq!(ns.domain, PolicyDomain::Chrome);
        assert_eq!(ns.component_id, "");
        assert!(map.equals(&policy));
        assert!(it.next().is_none());
        drop(it);
        assert!(bundle.get(&ext_ns(K_EXTENSION_0)).is_empty());

        assert!(!bundle.is_empty());
        bundle.clear();
        assert!(bundle.is_empty());
    }

    #[test]
    fn copy_from() {
        let mut bundle0: PolicyBundle<TestPolicyMap> = PolicyBundle::new();
        let empty: PolicyBundle<TestPolicyMap> = PolicyBundle::new();

        add_test_policies(bundle0.get_mut(&chrome_ns()));
        add_test_policies(bundle0.get_mut(&ext_ns(K_EXTENSION_0)));
        assert!(!bundle0.is_empty());
        assert!(empty.is_empty());

        let mut policy = TestPolicyMap::default();
        add_test_policies(&mut policy);
        assert!(bundle0.get(&chrome_ns()).equals(&policy));
        assert!(bundle0.get(&ext_ns(K_EXTENSION_0)).equals(&policy));

        let mut bundle1 = bundle0.clone_bundle();
        assert!(!bundle0.is_empty());
        assert!(!bundle1.is_empty());
        assert!(bundle0.get(&chrome_ns()).equals(&policy));
        assert!(bundle0.get(&ext_ns(K_EXTENSION_0)).equals(&policy));
        assert!(bundle1.get(&ext_ns(K_EXTENSION_0)).equals(&policy));

        // The copy does not share maps with the original.
        bundle1
            .get_mut(&chrome_ns())
            .set(K_POLICY_0, POLICY_LEVEL_MANDATORY, POLICY_SCOPE_USER, 9);
        assert!(!bundle1.get(&chrome_ns()).equals(&policy));
        assert!(bundle0.get(&chrome_ns()).equals(&policy));
    }

    #[test]
    fn merge_from_keeps_and_copies_namespaces() {
        let mut bundle0: PolicyBundle<TestPolicyMap> = PolicyBundle::new();
        let mut bundle1: PolicyBundle<TestPolicyMap> = PolicyBundle::new();
        bundle0.get_mut(&ext_ns(K_EXTENSION_0)).set(
            K_POLICY_0,
            POLICY_LEVEL_MANDATORY,
            POLICY_SCOPE_USER,
            0,
        );
        bundle1.get_mut(&ext_ns(K_EXTENSION_1)).set(
            K_POLICY_0,
            POLICY_LEVEL_MANDATORY,
            POLICY_SCOPE_USER,
            1,
        );
        bundle1.get_mut(&ext_ns(K_EXTENSION_2)).set(
            K_POLICY_0,
            POLICY_LEVEL_MANDATORY,
            POLICY_SCOPE_USER,
            2,
        );

        let mut merged: PolicyBundle<TestPolicyMap> = PolicyBundle::new();
        merged.merge_from(&bundle0);
        merged.merge_from(&bundle1);
        merged.merge_from(&PolicyBundle::new());

        // A namespace only in `bundle0` or only in `bundle1` is copied as is.
        assert!(merged
            .get(&ext_ns(K_EXTENSION_0))
            .equals(bundle0.get(&ext_ns(K_EXTENSION_0))));
        assert!(merged
            .get(&ext_ns(K_EXTENSION_1))
            .equals(bundle1.get(&ext_ns(K_EXTENSION_1))));
        assert!(merged
            .get(&ext_ns(K_EXTENSION_2))
            .equals(bundle1.get(&ext_ns(K_EXTENSION_2))));
        assert_eq!(merged.iter().count(), 3);
    }

    #[test]
    fn merge_from_does_not_change_the_source() {
        let mut bundle0: PolicyBundle<TestPolicyMap> = PolicyBundle::new();
        bundle0
            .get_mut(&chrome_ns())
            .set(K_POLICY_0, POLICY_LEVEL_MANDATORY, POLICY_SCOPE_USER, 5);
        let source = bundle0.clone_bundle();

        let mut merged: PolicyBundle<TestPolicyMap> = PolicyBundle::new();
        merged.merge_from(&bundle0);
        merged
            .get_mut(&chrome_ns())
            .set("extra", POLICY_LEVEL_MANDATORY, POLICY_SCOPE_USER, 6);
        assert!(bundle0.equals(&source));
    }

    #[test]
    fn equals() {
        let mut bundle: PolicyBundle<TestPolicyMap> = PolicyBundle::new();
        add_test_policies(bundle.get_mut(&chrome_ns()));
        add_test_policies(bundle.get_mut(&ext_ns(K_EXTENSION_0)));

        let mut other: PolicyBundle<TestPolicyMap> = PolicyBundle::new();
        assert!(!bundle.equals(&other));
        other = bundle.clone_bundle();
        assert!(bundle.equals(&other));

        add_test_policies(bundle.get_mut(&ext_ns(K_EXTENSION_1)));
        assert!(!bundle.equals(&other));
        other = bundle.clone_bundle();
        assert!(bundle.equals(&other));
        add_test_policies(other.get_mut(&ext_ns(K_EXTENSION_2)));
        assert!(!bundle.equals(&other));

        other = bundle.clone_bundle();
        bundle.get_mut(&chrome_ns()).set(
            K_POLICY_0,
            POLICY_LEVEL_MANDATORY,
            POLICY_SCOPE_USER,
            123,
        );
        assert!(!bundle.equals(&other));
        other = bundle.clone_bundle();
        assert!(bundle.equals(&other));
        bundle.get_mut(&chrome_ns()).set(
            K_POLICY_0,
            POLICY_LEVEL_MANDATORY,
            POLICY_SCOPE_MACHINE,
            123,
        );
        assert!(!bundle.equals(&other));

        // Non-const get() that does not add a policy leaves the bundles equal:
        // an empty map equals a missing entry.
        bundle.clear();
        other.clear();
        let _ = bundle.get_mut(&chrome_ns());
        assert!(bundle.equals(&other));
        bundle.get_mut(&chrome_ns()).set(
            K_POLICY_0,
            POLICY_LEVEL_MANDATORY,
            POLICY_SCOPE_USER,
            123,
        );
        assert!(!bundle.equals(&other));
    }

    #[test]
    fn empty_entry_equals_missing_entry() {
        let mut bundle: PolicyBundle<TestPolicyMap> = PolicyBundle::new();
        let _ = bundle.get_mut(&ext_ns(K_EXTENSION_0));
        assert!(!bundle.is_empty());
        let other: PolicyBundle<TestPolicyMap> = PolicyBundle::new();
        assert!(bundle.equals(&other));
        assert!(other.equals(&bundle));
    }
}
