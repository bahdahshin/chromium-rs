// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/payments/content/payment_app_unittest.cc`: `SortApps` and
//! `SortAppsBasedOnSupportedDelegations`, with each of the five
//! `RequiredPaymentOptions` as one test. The C++ tests are parameterized over
//! those five values, and each of them is a `TEST_P` instance here.
//!
//! The C++ tests build `ServiceWorkerPaymentApp`, which is in no slice. The
//! fake [`FakeServiceWorkerApp`] stands in for it. The sort calls only the
//! type, `CanPreselect` and the four `Handles*` methods, and the fake answers
//! those as `ServiceWorkerPaymentApp` does for the test's inputs: a delegation
//! is handled when the stored app supports it and the spec requests it. The
//! other methods of the trait panic, so a sort that called them would fail.
//! [`sort_apps`] is called on the fakes directly.

use super::*;

/// `RequiredPaymentOptions`: the fields that the spec requests.
#[derive(Clone, Copy, Debug, PartialEq)]
enum RequiredPaymentOptions {
    NoOption,
    ShippingAddress,
    ContactInformation,
    PayerEmail,
    ContactInformationAndShippingAddress,
}

/// The four delegations that the sort reads. A spec requests some of them, and
/// a stored app supports some of them.
#[derive(Clone, Copy, Debug, Default)]
struct Delegations {
    shipping_address: bool,
    payer_name: bool,
    payer_email: bool,
    payer_phone: bool,
}

/// The fields that `CreateSpec` requests for `option`.
fn requested_by(option: RequiredPaymentOptions) -> Delegations {
    match option {
        RequiredPaymentOptions::NoOption => Delegations::default(),
        RequiredPaymentOptions::ShippingAddress => Delegations {
            shipping_address: true,
            ..Delegations::default()
        },
        RequiredPaymentOptions::ContactInformation => Delegations {
            payer_name: true,
            payer_email: true,
            payer_phone: true,
            ..Delegations::default()
        },
        RequiredPaymentOptions::PayerEmail => Delegations {
            payer_email: true,
            ..Delegations::default()
        },
        RequiredPaymentOptions::ContactInformationAndShippingAddress => Delegations {
            shipping_address: true,
            payer_name: true,
            payer_email: true,
            payer_phone: true,
        },
    }
}

/// `CreateServiceWorkerPaymentApp`: an app that can preselect or not, with the
/// delegations it supports and the ones the spec requests.
struct FakeServiceWorkerApp {
    id: &'static str,
    base: PaymentAppBase,
    can_preselect: bool,
    /// What the app handles: supported and requested.
    handled: Delegations,
}

impl FakeServiceWorkerApp {
    fn new(
        id: &'static str,
        can_preselect: bool,
        supported: Delegations,
        requested: Delegations,
    ) -> Self {
        Self {
            id,
            base: PaymentAppBase::new(0, PaymentAppType::ServiceWorkerApp),
            can_preselect,
            handled: Delegations {
                shipping_address: supported.shipping_address && requested.shipping_address,
                payer_name: supported.payer_name && requested.payer_name,
                payer_email: supported.payer_email && requested.payer_email,
                payer_phone: supported.payer_phone && requested.payer_phone,
            },
        }
    }
}

impl PaymentApp for FakeServiceWorkerApp {
    fn base(&self) -> &PaymentAppBase {
        &self.base
    }

    fn invoke_payment_app(&mut self, _delegate: Weak<dyn PaymentAppDelegate>) {
        unreachable!("the sort does not invoke an app")
    }

    fn is_complete_for_payment(&self) -> bool {
        unreachable!("the sort does not ask whether an app is complete")
    }

    fn can_preselect(&self) -> bool {
        self.can_preselect
    }

    fn get_missing_info_label(&self) -> String16 {
        unreachable!("the sort does not read a label")
    }

    fn has_enrolled_instrument(&self) -> bool {
        unreachable!("the sort does not ask for instruments")
    }

    fn needs_installation(&self) -> bool {
        unreachable!("the sort does not ask whether an app needs installation")
    }

    fn get_id(&self) -> String {
        self.id.to_owned()
    }

    fn get_label(&self) -> String16 {
        unreachable!("the sort does not read a label")
    }

    fn get_sublabel(&self) -> String16 {
        unreachable!("the sort does not read a sublabel")
    }

    fn is_valid_for_modifier(&self, _method: &str) -> bool {
        unreachable!("the sort does not check modifiers")
    }

    fn handles_shipping_address(&self) -> bool {
        self.handled.shipping_address
    }

    fn handles_payer_name(&self) -> bool {
        self.handled.payer_name
    }

    fn handles_payer_email(&self) -> bool {
        self.handled.payer_email
    }

    fn handles_payer_phone(&self) -> bool {
        self.handled.payer_phone
    }
}

/// The body of `PaymentAppTest::SortApps` for one `RequiredPaymentOptions`.
fn sort_apps_for(required: RequiredPaymentOptions) {
    let requested = requested_by(required);
    let none = Delegations::default();

    // Add a non-preselectable sw based payment app.
    let non_preselectable_sw_app =
        FakeServiceWorkerApp::new("non_preselectable_sw_app", false, none, requested);
    // Add a preselectable sw based payment app.
    let preselectable_sw_app =
        FakeServiceWorkerApp::new("preselectable_sw_app", true, none, requested);

    let mut apps: Vec<&dyn PaymentApp> = vec![&non_preselectable_sw_app, &preselectable_sw_app];

    // Sort the apps and validate the new order.
    sort_apps(&mut apps);
    let mut i = 0;
    assert_eq!(apps[i].get_id(), "preselectable_sw_app");
    i += 1;
    assert_eq!(apps[i].get_id(), "non_preselectable_sw_app");
}

/// The body of `PaymentAppTest::SortAppsBasedOnSupportedDelegations` for one
/// `RequiredPaymentOptions`.
fn sort_apps_based_on_supported_delegations_for(required: RequiredPaymentOptions) {
    let requested = requested_by(required);
    let shipping = Delegations {
        shipping_address: true,
        ..Delegations::default()
    };
    let email = Delegations {
        payer_email: true,
        ..Delegations::default()
    };
    let contact = Delegations {
        payer_name: true,
        payer_email: true,
        payer_phone: true,
        ..Delegations::default()
    };
    let shipping_and_contact = Delegations {
        shipping_address: true,
        payer_name: true,
        payer_email: true,
        payer_phone: true,
    };

    // A preselectable sw based payment app which does not support shipping or
    // contact delegation.
    let does_not_support_delegations = FakeServiceWorkerApp::new(
        "does_not_support_delegations",
        true,
        Delegations::default(),
        requested,
    );
    // A preselectable sw based payment app which handles shipping.
    let handles_shipping_address =
        FakeServiceWorkerApp::new("handles_shipping_address", true, shipping, requested);
    // A preselectable sw based payment app which handles payer's email.
    let handles_payer_email =
        FakeServiceWorkerApp::new("handles_payer_email", true, email, requested);
    // A preselectable sw based payment app which handles contact information.
    let handles_contact_info =
        FakeServiceWorkerApp::new("handles_contact_info", true, contact, requested);
    // A preselectable sw based payment app which handles both shipping address
    // and contact information.
    let handles_shipping_and_contact = FakeServiceWorkerApp::new(
        "handles_shipping_and_contact",
        true,
        shipping_and_contact,
        requested,
    );

    let mut apps: Vec<&dyn PaymentApp> = vec![
        &does_not_support_delegations,
        &handles_shipping_address,
        &handles_payer_email,
        &handles_contact_info,
        &handles_shipping_and_contact,
    ];

    sort_apps(&mut apps);

    // The order that each case of the C++ switch expects.
    let expected: [&str; 5] = match required {
        // When no payment option is required the order of the payment apps
        // does not change.
        RequiredPaymentOptions::NoOption => [
            "does_not_support_delegations",
            "handles_shipping_address",
            "handles_payer_email",
            "handles_contact_info",
            "handles_shipping_and_contact",
        ],
        // apps that handle shipping address come first, then the rest in order.
        RequiredPaymentOptions::ShippingAddress => [
            "handles_shipping_address",
            "handles_shipping_and_contact",
            "does_not_support_delegations",
            "handles_payer_email",
            "handles_contact_info",
        ],
        // apps that handle all required contact information come first.
        RequiredPaymentOptions::ContactInformation => [
            "handles_contact_info",
            "handles_shipping_and_contact",
            "handles_payer_email",
            "does_not_support_delegations",
            "handles_shipping_address",
        ],
        RequiredPaymentOptions::PayerEmail => [
            "handles_payer_email",
            "handles_contact_info",
            "handles_shipping_and_contact",
            "does_not_support_delegations",
            "handles_shipping_address",
        ],
        RequiredPaymentOptions::ContactInformationAndShippingAddress => [
            "handles_shipping_and_contact",
            "handles_shipping_address",
            "handles_contact_info",
            "handles_payer_email",
            "does_not_support_delegations",
        ],
    };
    for (index, id) in expected.iter().enumerate() {
        assert_eq!(apps[index].get_id(), *id);
    }
}

#[test]
fn sort_apps_all_0_no_option() {
    sort_apps_for(RequiredPaymentOptions::NoOption);
}

#[test]
fn sort_apps_all_1_shipping_address() {
    sort_apps_for(RequiredPaymentOptions::ShippingAddress);
}

#[test]
fn sort_apps_all_2_contact_information() {
    sort_apps_for(RequiredPaymentOptions::ContactInformation);
}

#[test]
fn sort_apps_all_3_payer_email() {
    sort_apps_for(RequiredPaymentOptions::PayerEmail);
}

#[test]
fn sort_apps_all_4_contact_information_and_shipping_address() {
    sort_apps_for(RequiredPaymentOptions::ContactInformationAndShippingAddress);
}

#[test]
fn sort_apps_based_on_supported_delegations_all_0_no_option() {
    sort_apps_based_on_supported_delegations_for(RequiredPaymentOptions::NoOption);
}

#[test]
fn sort_apps_based_on_supported_delegations_all_1_shipping_address() {
    sort_apps_based_on_supported_delegations_for(RequiredPaymentOptions::ShippingAddress);
}

#[test]
fn sort_apps_based_on_supported_delegations_all_2_contact_information() {
    sort_apps_based_on_supported_delegations_for(RequiredPaymentOptions::ContactInformation);
}

#[test]
fn sort_apps_based_on_supported_delegations_all_3_payer_email() {
    sort_apps_based_on_supported_delegations_for(RequiredPaymentOptions::PayerEmail);
}

#[test]
fn sort_apps_based_on_supported_delegations_all_4_contact_information_and_shipping_address() {
    sort_apps_based_on_supported_delegations_for(
        RequiredPaymentOptions::ContactInformationAndShippingAddress,
    );
}
