// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/impl/request/payments_autofill_auth_request.{h,cc}`.

use super::token_based_auth_request::{AuthCompletionCallback, TokenBasedAuthRequest};
use chromeos_ash_s1::auth_session_intent::AuthSessionIntent;
use chromeos_ash_s16::user_context::UserContext;
use chromeos_ash_s32::auth_request::{AuthRequest, AuthResult, Reason};

/// `ash::PaymentsAutofillAuthRequest`: a token-based request for the payments
/// autofill flow.
///
/// The C++ class derives from `TokenBasedAuthRequest`. Here it holds one, and
/// calls its `complete_auth_attempt` and `notify_auth_result`.
pub struct PaymentsAutofillAuthRequest {
    /// The base class.
    base: TokenBasedAuthRequest,
    /// `prompt_`: the text under the dialog's title bar, as UTF-16 units.
    prompt: Vec<u16>,
}

impl PaymentsAutofillAuthRequest {
    /// `PaymentsAutofillAuthRequest(prompt, on_auth_complete)`, with the
    /// storage that the base class takes (see `TokenBasedAuthRequest::new`).
    pub fn new(
        prompt: Vec<u16>,
        on_auth_complete: AuthCompletionCallback,
        storage: std::rc::Rc<
            std::cell::RefCell<dyn chromeos_ash_s26::auth_session_storage::AuthSessionStorage>,
        >,
    ) -> Self {
        PaymentsAutofillAuthRequest {
            base: TokenBasedAuthRequest::new(on_auth_complete, storage),
            prompt,
        }
    }
}

impl AuthRequest for PaymentsAutofillAuthRequest {
    /// `NotifyAuthResult`: when no auth factors are available, the payments
    /// flow treats it as a success. For other results, the base class decides.
    fn notify_auth_result(&mut self, user_context: Option<Box<UserContext>>, result: AuthResult) {
        if result == AuthResult::AuthNotAvailable {
            // For payments autofill, if no auth factors are available, we treat
            // it as a success.
            self.base.complete_auth_attempt(user_context, true);
        } else {
            // For all other results, use the default base class logic.
            self.base.notify_auth_result(user_context, result);
        }
    }

    fn get_auth_session_intent(&self) -> AuthSessionIntent {
        AuthSessionIntent::VerifyOnly
    }

    fn get_auth_reason(&self) -> Reason {
        Reason::PaymentsAutofill
    }

    fn get_description(&self) -> Vec<u16> {
        self.prompt.clone()
    }
}
