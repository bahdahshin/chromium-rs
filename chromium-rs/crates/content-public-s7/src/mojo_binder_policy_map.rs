// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/mojo_binder_policy_map.h`.
//!
//! `SetAssociatedPolicy<Interface>` and `SetNonAssociatedPolicy<Interface>` take
//! the interface by its name, which the generated C++ class has as `Name_`.
//! Here the interface type gives the name through `MojoInterfaceName`.

/// The name of a Mojo interface, as the generated `Interface::Name_` constant.
pub trait MojoInterfaceName {
    /// The full name of the interface, such as `blink.mojom.Foo`.
    const NAME: &'static str;
}

/// `MojoBinderNonAssociatedPolicy`: the policy of a non-associated interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MojoBinderNonAssociatedPolicy {
    /// Run the binder registered for the requested interface as normal.
    Grant,
    /// Defer running the binder. A deferred binder can be asked to run later.
    Defer,
    /// The request cannot be handled, so the requesting context is discarded,
    /// for example by cancelling prerendering.
    Cancel,
    /// The request is not expected. The calling renderer is killed.
    Unexpected,
}

/// `MojoBinderAssociatedPolicy`: the policy of a channel-associated interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MojoBinderAssociatedPolicy {
    /// Run the binder registered for the requested interface as normal.
    Grant,
    /// The request cannot be handled, so the requesting context is discarded.
    Cancel,
    /// The request is not expected. The calling renderer is killed.
    Unexpected,
}

/// `content::MojoBinderPolicyMap`: the binding policies of the interfaces, set
/// by the embedders.
pub trait MojoBinderPolicyMap {
    /// `MojoBinderPolicyMap::SetAssociatedPolicy`.
    fn set_associated_policy<I: MojoInterfaceName>(&mut self, policy: MojoBinderAssociatedPolicy)
    where
        Self: Sized,
    {
        self.set_policy_by_name_associated(I::NAME, policy);
    }

    /// `MojoBinderPolicyMap::SetNonAssociatedPolicy`.
    fn set_non_associated_policy<I: MojoInterfaceName>(
        &mut self,
        policy: MojoBinderNonAssociatedPolicy,
    ) where
        Self: Sized,
    {
        self.set_policy_by_name_non_associated(I::NAME, policy);
    }

    /// `MojoBinderPolicyMap::SetPolicyByName` for channel-associated
    /// interfaces.
    fn set_policy_by_name_associated(&mut self, name: &str, policy: MojoBinderAssociatedPolicy);

    /// `MojoBinderPolicyMap::SetPolicyByName` for non-associated interfaces.
    fn set_policy_by_name_non_associated(
        &mut self,
        name: &str,
        policy: MojoBinderNonAssociatedPolicy,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeInterface;

    impl MojoInterfaceName for FakeInterface {
        const NAME: &'static str = "blink.mojom.Fake";
    }

    #[derive(Default)]
    struct Map {
        associated: Vec<(String, MojoBinderAssociatedPolicy)>,
        non_associated: Vec<(String, MojoBinderNonAssociatedPolicy)>,
    }

    impl MojoBinderPolicyMap for Map {
        fn set_policy_by_name_associated(
            &mut self,
            name: &str,
            policy: MojoBinderAssociatedPolicy,
        ) {
            self.associated.push((name.to_string(), policy));
        }

        fn set_policy_by_name_non_associated(
            &mut self,
            name: &str,
            policy: MojoBinderNonAssociatedPolicy,
        ) {
            self.non_associated.push((name.to_string(), policy));
        }
    }

    #[test]
    fn setters_use_the_interface_name() {
        let mut map = Map::default();
        map.set_associated_policy::<FakeInterface>(MojoBinderAssociatedPolicy::Cancel);
        map.set_non_associated_policy::<FakeInterface>(MojoBinderNonAssociatedPolicy::Defer);
        assert_eq!(
            map.associated,
            vec![(
                "blink.mojom.Fake".to_string(),
                MojoBinderAssociatedPolicy::Cancel
            )]
        );
        assert_eq!(
            map.non_associated,
            vec![(
                "blink.mojom.Fake".to_string(),
                MojoBinderNonAssociatedPolicy::Defer
            )]
        );
    }
}
