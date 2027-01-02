// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/wallet/core/browser/network/wallet_http_client.h`.
//!
//! The interface. `Pass` (`pass.pb.h`) and the consent session id
//! (`consent_auditor::ConsentAuditor::SessionId`) are not in a crate that this
//! crate can depend on, so the trait takes them as type parameters.

use chromium_proto::components::wallet::core::browser::proto::common::LegalMessage;
use chromium_proto::components::wallet::core::browser::proto::private_pass::PrivatePass;

/// `WalletHttpClient::WalletRequestError`. The values are those of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalletRequestError {
    GenericError = 1,
    AccessTokenFetchFailed = 2,
    ParseResponseFailed = 3,
}

/// `WalletHttpClient::PassType`: the type of pass for which to get upsert
/// details.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PassType {
    #[default]
    Unspecified = 0,
    VehicleRegistration = 1,
    LoyaltyCard = 2,
}

/// `WalletHttpClient::UserEligibility`: the user's eligibility status for
/// privacy disclosure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UserEligibility {
    #[default]
    Unspecified = 0,
    Eligible = 1,
    Ineligible = 2,
}

/// `WalletHttpClient::PassUpsertDetails`: details retrieved prior to upserting a
/// pass.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PassUpsertDetails {
    /// The localized legal disclosure message, with its encrypted context token.
    /// `None` if the user or account is ineligible for legal disclosures.
    pub legal_message: Option<LegalMessage>,
    /// The user's eligibility status for receiving privacy disclosures.
    pub user_eligibility: UserEligibility,
}

/// `base::expected<T, WalletRequestError>`.
pub type Expected<T> = Result<T, WalletRequestError>;

/// `WalletHttpClient::UpsertPublicPassCallback`. On success it gets the pass id
/// as it is stored in the Wallet backend.
pub type UpsertPublicPassCallback = Box<dyn FnOnce(&Expected<String>)>;

/// `WalletHttpClient::UpsertPrivatePassCallback`.
pub type UpsertPrivatePassCallback = Box<dyn FnOnce(&Expected<PrivatePass>)>;

/// `WalletHttpClient::GetUnmaskedPassCallback`.
pub type GetUnmaskedPassCallback = Box<dyn FnOnce(&Expected<PrivatePass>)>;

/// `WalletHttpClient::GetDetailsForUpsertPassCallback`.
pub type GetDetailsForUpsertPassCallback = Box<dyn FnOnce(Expected<PassUpsertDetails>)>;

/// `WalletHttpClient::HttpResponse`.
pub type HttpResponse = Expected<String>;

/// `WalletHttpClient`: the requests to the Wallet backend. `P` is the pass type
/// and `S` the consent session id.
pub trait WalletHttpClient<P, S> {
    /// Upserts a pass to the Wallet backend. If the `pass.id` is missing, it saves
    /// a new pass. If the `pass.id` is present, it updates the existing pass.
    fn upsert_public_pass(&mut self, pass: P, callback: UpsertPublicPassCallback);

    /// Upserts a pass to the Wallet backend.
    /// - If the `pass.id` is missing, it saves a new pass. In this case, a
    ///   `session_id` must be provided, which identifies the consent given by the
    ///   user.
    /// - If the `pass.id` is present, it updates the existing pass. No
    ///   `session_id` is required, as the `pass.id` already has consent.
    fn upsert_private_pass(
        &mut self,
        pass: PrivatePass,
        session_id: Option<S>,
        callback: UpsertPrivatePassCallback,
    );

    /// Retrieves the unmasked version of the pass for the given `pass_id`.
    fn get_unmasked_pass(&mut self, pass_id: &str, callback: GetUnmaskedPassCallback);

    /// Retrieves details (legal message and its embedded context token) needed
    /// prior to upserting a pass. The C++ method has an empty body, and so does
    /// this default method.
    fn get_details_for_upsert_pass(
        &mut self,
        pass_type: PassType,
        callback: GetDetailsForUpsertPassCallback,
    ) {
        let _ = (pass_type, callback);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct FakeClient {
        requests: Vec<String>,
    }

    impl WalletHttpClient<String, i64> for FakeClient {
        fn upsert_public_pass(&mut self, pass: String, callback: UpsertPublicPassCallback) {
            self.requests.push(format!("public:{pass}"));
            callback(&Ok("pass-1".to_string()));
        }

        fn upsert_private_pass(
            &mut self,
            pass: PrivatePass,
            session_id: Option<i64>,
            callback: UpsertPrivatePassCallback,
        ) {
            self.requests.push(format!("private:{session_id:?}"));
            callback(&Ok(pass));
        }

        fn get_unmasked_pass(&mut self, pass_id: &str, callback: GetUnmaskedPassCallback) {
            self.requests.push(format!("unmask:{pass_id}"));
            callback(&Err(WalletRequestError::ParseResponseFailed));
        }
    }

    #[test]
    fn enum_values_are_the_c_values() {
        assert_eq!(1, WalletRequestError::GenericError as i32);
        assert_eq!(2, WalletRequestError::AccessTokenFetchFailed as i32);
        assert_eq!(3, WalletRequestError::ParseResponseFailed as i32);
        assert_eq!(0, PassType::Unspecified as i32);
        assert_eq!(1, PassType::VehicleRegistration as i32);
        assert_eq!(2, PassType::LoyaltyCard as i32);
        assert_eq!(0, UserEligibility::Unspecified as i32);
        assert_eq!(1, UserEligibility::Eligible as i32);
        assert_eq!(2, UserEligibility::Ineligible as i32);
    }

    #[test]
    fn upsert_details_default_to_unspecified() {
        let details = PassUpsertDetails::default();
        assert!(details.legal_message.is_none());
        assert_eq!(UserEligibility::Unspecified, details.user_eligibility);
    }

    #[test]
    fn callbacks_receive_the_results() {
        let mut client = FakeClient::default();
        let seen = Rc::new(RefCell::new(None));
        let seen_in_callback = Rc::clone(&seen);
        client.upsert_public_pass(
            "card".to_string(),
            Box::new(move |result| {
                *seen_in_callback.borrow_mut() = Some(result.clone());
            }),
        );
        assert_eq!(Some(Ok("pass-1".to_string())), *seen.borrow());

        let unmasked = Rc::new(RefCell::new(None));
        let unmasked_in_callback = Rc::clone(&unmasked);
        client.get_unmasked_pass(
            "p2",
            Box::new(move |result| {
                *unmasked_in_callback.borrow_mut() =
                    Some(*result == Err(WalletRequestError::ParseResponseFailed));
            }),
        );
        assert_eq!(Some(true), *unmasked.borrow());
        assert_eq!(
            vec!["public:card".to_string(), "unmask:p2".to_string()],
            client.requests
        );
    }

    #[test]
    fn details_request_without_an_implementation_does_nothing() {
        struct Empty;
        impl WalletHttpClient<(), ()> for Empty {
            fn upsert_public_pass(&mut self, _: (), _: UpsertPublicPassCallback) {}
            fn upsert_private_pass(
                &mut self,
                _: PrivatePass,
                _: Option<()>,
                _: UpsertPrivatePassCallback,
            ) {
            }
            fn get_unmasked_pass(&mut self, _: &str, _: GetUnmaskedPassCallback) {}
        }
        let called = Rc::new(RefCell::new(false));
        let called_in_callback = Rc::clone(&called);
        Empty.get_details_for_upsert_pass(
            PassType::LoyaltyCard,
            Box::new(move |_| *called_in_callback.borrow_mut() = true),
        );
        assert!(!*called.borrow());
    }
}
