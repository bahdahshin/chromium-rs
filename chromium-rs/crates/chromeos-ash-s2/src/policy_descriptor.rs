// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/session_manager/policy_descriptor.h` and
//! `.cc`.
//!
//! `MakePolicyDescriptor` builds a `login_manager::PolicyDescriptor`, a protocol
//! buffer generated from `login_manager/policy_descriptor.proto`. That file is not
//! in the source tree, and no crate has the message or its enums. The message is
//! therefore supplied by the caller through the trait [`PolicyDescriptorMessage`],
//! and the function ports only its own logic, which sets the three fields.

/// The `login_manager::PolicyDescriptor` message, as far as
/// [`make_policy_descriptor`] uses it. The caller implements it for the generated
/// protocol buffer.
pub trait PolicyDescriptorMessage: Default {
    /// `login_manager::PolicyAccountType`.
    type AccountType;

    /// `login_manager::PolicyDomain`.
    type Domain;

    /// `set_account_type`.
    fn set_account_type(&mut self, account_type: Self::AccountType);

    /// `set_account_id`.
    fn set_account_id(&mut self, account_id: &str);

    /// `set_domain`.
    fn set_domain(&mut self, domain: Self::Domain);
}

/// `ash::MakePolicyDescriptor`: returns a new descriptor whose account type,
/// account id and domain are the given values.
pub fn make_policy_descriptor<M: PolicyDescriptorMessage>(
    account_type: M::AccountType,
    domain: M::Domain,
    account_id: &str,
) -> M {
    let mut descriptor = M::default();
    descriptor.set_account_type(account_type);
    descriptor.set_account_id(account_id);
    descriptor.set_domain(domain);
    descriptor
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for the generated message. Its enum values are not the wire
    /// values of `login_manager`, so only the copying of the fields is checked.
    #[derive(Debug, Default, PartialEq, Eq)]
    struct TestDescriptor {
        account_type: Option<TestAccountType>,
        account_id: String,
        domain: Option<TestDomain>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum TestAccountType {
        DeviceLocalAccount,
        User,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum TestDomain {
        Chrome,
        ExtensionInstall,
    }

    impl PolicyDescriptorMessage for TestDescriptor {
        type AccountType = TestAccountType;
        type Domain = TestDomain;

        fn set_account_type(&mut self, account_type: TestAccountType) {
            self.account_type = Some(account_type);
        }

        fn set_account_id(&mut self, account_id: &str) {
            self.account_id = account_id.to_string();
        }

        fn set_domain(&mut self, domain: TestDomain) {
            self.domain = Some(domain);
        }
    }

    const EMPTY_ACCOUNT_ID: &str = "";

    #[test]
    fn make_chrome_policy_descriptor() {
        let descriptor = make_policy_descriptor::<TestDescriptor>(
            TestAccountType::DeviceLocalAccount,
            TestDomain::Chrome,
            EMPTY_ACCOUNT_ID,
        );
        assert_eq!(
            descriptor.account_type,
            Some(TestAccountType::DeviceLocalAccount)
        );
        assert_eq!(descriptor.account_id, EMPTY_ACCOUNT_ID);
        assert_eq!(descriptor.domain, Some(TestDomain::Chrome));
    }

    #[test]
    fn make_extension_install_policy_descriptor() {
        let descriptor = make_policy_descriptor::<TestDescriptor>(
            TestAccountType::User,
            TestDomain::ExtensionInstall,
            EMPTY_ACCOUNT_ID,
        );
        assert_eq!(descriptor.account_type, Some(TestAccountType::User));
        assert_eq!(descriptor.account_id, EMPTY_ACCOUNT_ID);
        assert_eq!(descriptor.domain, Some(TestDomain::ExtensionInstall));
    }
}
