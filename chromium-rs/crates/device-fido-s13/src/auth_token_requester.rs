// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/auth_token_requester.h` and `auth_token_requester.cc`.
//!
//! [`AuthTokenRequester`] obtains a pinUvAuthToken from one authenticator. It
//! tries internal user verification first when the authenticator supports it,
//! and then a PIN. It asks the delegate for the PIN and for touches.
//!
//! The C++ class keeps raw pointers and binds its callbacks with weak
//! pointers. Here the state is in an `Rc`, and every callback holds a `Weak`
//! to it, so a callback that runs after the requester is dropped does nothing.
//!
//! The delegate and the authenticator are held in `RefCell`s. A call into
//! either one is made through [`Shared::call`], which keeps the borrow only for
//! the call itself. A callback that the delegate or the authenticator runs
//! synchronously, inside such a call, is queued and runs as soon as the call
//! has returned. So the C++ order is kept, and a callback never meets a borrow
//! that is still held: a delegate may hand over its PIN from inside
//! `collect_pin`, and an authenticator may answer from inside `get_touch`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use device_fido_s1::fido_constants::CtapDeviceResponseCode;
use device_fido_s3::pin::{
    validate_pin_utf16, EmptyResponse, Permissions, PinEntryError, PinEntryReason, RetriesResponse,
    TokenResponse,
};
use device_fido_s5::authenticator_supported_options::{
    ClientPinAvailability, UserVerificationAvailability,
};
use device_fido_s7::fido_authenticator::FidoAuthenticator;

/// The authenticator that an [`AuthTokenRequester`] works with. The delegate
/// receives the same handle.
pub type Authenticator<K> = Rc<RefCell<dyn FidoAuthenticator<Key = K>>>;

/// `AuthTokenRequester::Delegate::ProvidePINCallback`: receives the PIN as
/// UTF-16 code units, as `std::u16string` does in C++.
pub type ProvidePinCallback = Box<dyn FnOnce(Vec<u16>)>;

/// `AuthTokenRequester::Result`. The values from `kPreTouch...` on are
/// returned without a touch from the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthTokenRequesterResult {
    Success,
    PreTouchUnsatisfiableRequest,
    PreTouchAuthenticatorResponseInvalid,
    PostTouchAuthenticatorResponseInvalid,
    PostTouchAuthenticatorOperationDenied,
    PostTouchAuthenticatorPinSoftLock,
    PostTouchAuthenticatorPinHardLock,
    PostTouchAuthenticatorInternalUvLock,
}

/// `AuthTokenRequester::Options`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// The pinUvAuthToken permissions to request with the token. The
    /// constructor sorts them and removes duplicates, as the C++ `std::set` does.
    pub token_permissions: Vec<Permissions>,
    /// The permissions RP ID for the token to be requested.
    pub rp_id: Option<String>,
    /// Whether to skip the touch before a PIN is requested.
    pub skip_pin_touch: bool,
    /// Whether internal user verification was already locked for the
    /// authenticator when this requester was built.
    pub internal_uv_locked: bool,
}

/// `AuthTokenRequester::Delegate`.
pub trait AuthTokenRequesterDelegate<K> {
    /// `AuthenticatorSelectedForPINUVAuthToken`: the user has touched this
    /// authenticator. Returns false if another authenticator was chosen.
    fn authenticator_selected_for_pin_uv_auth_token(
        &mut self,
        authenticator: &Authenticator<K>,
    ) -> bool;

    /// `CollectPIN`: asks the user for a PIN. The PIN is given to
    /// `provide_pin_cb`, which may run before this method returns.
    fn collect_pin(
        &mut self,
        reason: PinEntryReason,
        error: PinEntryError,
        min_pin_length: u32,
        attempts: i32,
        provide_pin_cb: ProvidePinCallback,
    );

    /// `PromptForInternalUVRetry`.
    fn prompt_for_internal_uv_retry(&mut self, attempts: i32);

    /// `HavePINUVAuthTokenResultForAuthenticator`. `response` is `None`
    /// unless `result` is `Success`.
    fn have_pin_uv_auth_token_result_for_authenticator(
        &mut self,
        authenticator: &Authenticator<K>,
        result: AuthTokenRequesterResult,
        response: Option<TokenResponse>,
    );
}

/// A callback that waits for the call in progress to return.
type Job<K> = Box<dyn FnOnce(&Rc<Shared<K>>)>;

/// The state that the callbacks share.
struct Shared<K> {
    delegate: Rc<RefCell<dyn AuthTokenRequesterDelegate<K>>>,
    authenticator: Authenticator<K>,
    options: Options,
    authenticator_selected_result: Cell<Option<bool>>,
    is_internal_uv_retry: Cell<bool>,
    current_pin: RefCell<Option<String>>,
    internal_uv_locked: Cell<bool>,
    pin_invalid: Cell<bool>,
    pin_retries: Cell<i32>,
    /// The number of calls into the delegate or the authenticator in progress.
    depth: Cell<u32>,
    /// Callbacks that arrived during a call, in the order they arrived.
    deferred: RefCell<VecDeque<Job<K>>>,
}

/// `AuthTokenRequester`: obtains a pinUvAuthToken from an authenticator.
pub struct AuthTokenRequester<K> {
    shared: Rc<Shared<K>>,
}

/// Sorts the permissions and removes duplicates, as the C++ `std::set` does.
fn normalize_permissions(mut permissions: Vec<Permissions>) -> Vec<Permissions> {
    permissions.sort_by_key(|permission| *permission as u8);
    permissions.dedup();
    permissions
}

impl<K: 'static> AuthTokenRequester<K> {
    /// `AuthTokenRequester(delegate, authenticator, options)`. The C++ DCHECKs
    /// are `debug_assert!`s. Token permissions are sorted and deduplicated.
    pub fn new(
        delegate: Rc<RefCell<dyn AuthTokenRequesterDelegate<K>>>,
        authenticator: Authenticator<K>,
        mut options: Options,
    ) -> Self {
        options.token_permissions = normalize_permissions(options.token_permissions);
        debug_assert!(!options.token_permissions.is_empty());
        debug_assert!(options.rp_id.as_ref().is_none_or(|rp_id| !rp_id.is_empty()));
        let supports_pin_uv_auth_token =
            authenticator.borrow().options().supports_pin_uv_auth_token;
        // Authenticators with CTAP2.0-style pinToken support only support
        // certain default permissions.
        debug_assert!(
            supports_pin_uv_auth_token
                || options.token_permissions.iter().all(|permission| matches!(
                    permission,
                    Permissions::MakeCredential
                        | Permissions::GetAssertion
                        | Permissions::BioEnrollment
                        | Permissions::CredentialManagement
                ))
        );
        let internal_uv_locked = options.internal_uv_locked;
        Self {
            shared: Rc::new(Shared {
                delegate,
                authenticator,
                options,
                authenticator_selected_result: Cell::new(None),
                is_internal_uv_retry: Cell::new(false),
                current_pin: RefCell::new(None),
                internal_uv_locked: Cell::new(internal_uv_locked),
                pin_invalid: Cell::new(false),
                pin_retries: Cell::new(0),
                depth: Cell::new(0),
                deferred: RefCell::new(VecDeque::new()),
            }),
        }
    }

    /// `ObtainPINUVAuthToken()`: attempts to obtain a pinUvAuthToken from the
    /// authenticator.
    pub fn obtain_pin_uv_auth_token(&self) {
        self.shared.obtain_pin_uv_auth_token();
    }

    /// `authenticator()`.
    pub fn authenticator(&self) -> Authenticator<K> {
        self.shared.authenticator.clone()
    }
}

impl<K: 'static> Shared<K> {
    /// Makes one call into the delegate or the authenticator. The borrow of
    /// that object lasts only for `f`. Callbacks that `f` runs synchronously
    /// are run after it returns, by [`Shared::run_deferred`].
    fn call<R>(self: &Rc<Self>, f: impl FnOnce() -> R) -> R {
        self.depth.set(self.depth.get() + 1);
        let result = f();
        self.depth.set(self.depth.get() - 1);
        if self.depth.get() == 0 {
            self.run_deferred();
        }
        result
    }

    /// Calls a method of the delegate.
    fn with_delegate<R>(
        self: &Rc<Self>,
        f: impl FnOnce(&mut dyn AuthTokenRequesterDelegate<K>) -> R,
    ) -> R {
        self.call(|| f(&mut *self.delegate.borrow_mut()))
    }

    /// Calls a method of the authenticator.
    fn with_authenticator<R>(
        self: &Rc<Self>,
        f: impl FnOnce(&mut dyn FidoAuthenticator<Key = K>) -> R,
    ) -> R {
        self.call(|| f(&mut *self.authenticator.borrow_mut()))
    }

    /// Runs the callbacks that were queued during a call, in order. A callback
    /// may queue more, which is run in the same loop.
    fn run_deferred(self: &Rc<Self>) {
        loop {
            let job = self.deferred.borrow_mut().pop_front();
            match job {
                Some(job) => job(self),
                None => return,
            }
        }
    }

    /// Runs `job` now, or once the call in progress has returned.
    fn run_or_defer(self: &Rc<Self>, job: Job<K>) {
        if self.depth.get() > 0 {
            self.deferred.borrow_mut().push_back(job);
        } else {
            job(self);
        }
    }

    /// A callback without arguments that calls `f` on the requester. It does
    /// nothing if the requester has been dropped.
    fn defer0(self: &Rc<Self>, f: impl FnOnce(&Rc<Self>) + 'static) -> Box<dyn FnOnce()> {
        let weak = Rc::downgrade(self);
        Box::new(move || {
            if let Some(this) = weak.upgrade() {
                this.run_or_defer(Box::new(move |this: &Rc<Self>| f(this)));
            }
        })
    }

    /// A callback with one argument that calls `f` on the requester.
    fn defer1<A: 'static>(
        self: &Rc<Self>,
        f: impl FnOnce(&Rc<Self>, A) + 'static,
    ) -> Box<dyn FnOnce(A)> {
        let weak = Rc::downgrade(self);
        Box::new(move |a: A| {
            if let Some(this) = weak.upgrade() {
                this.run_or_defer(Box::new(move |this: &Rc<Self>| f(this, a)));
            }
        })
    }

    /// A callback with two arguments that calls `f` on the requester.
    fn defer2<A: 'static, B: 'static>(
        self: &Rc<Self>,
        f: impl FnOnce(&Rc<Self>, A, B) + 'static,
    ) -> Box<dyn FnOnce(A, B)> {
        let weak = Rc::downgrade(self);
        Box::new(move |a: A, b: B| {
            if let Some(this) = weak.upgrade() {
                this.run_or_defer(Box::new(move |this: &Rc<Self>| f(this, a, b)));
            }
        })
    }

    /// Copies the three option values that the flow branches on. No borrow of
    /// the authenticator is kept.
    fn auth_options(&self) -> (bool, UserVerificationAvailability, ClientPinAvailability) {
        let authenticator = self.authenticator.borrow();
        let options = authenticator.options();
        (
            options.supports_pin_uv_auth_token,
            options.user_verification_availability,
            options.client_pin_availability,
        )
    }

    fn client_pin_availability(&self) -> ClientPinAvailability {
        self.auth_options().2
    }

    /// `CurrentMinPINLength()`.
    fn min_pin_length(self: &Rc<Self>) -> u32 {
        self.with_authenticator(|authenticator| authenticator.current_min_pin_length())
    }

    /// `NewMinPINLength()`.
    fn new_min_pin_length(self: &Rc<Self>) -> u32 {
        self.with_authenticator(|authenticator| authenticator.new_min_pin_length())
    }

    /// `HavePINUVAuthTokenResultForAuthenticator` on the delegate.
    fn deliver(self: &Rc<Self>, result: AuthTokenRequesterResult, response: Option<TokenResponse>) {
        self.with_delegate(|delegate| {
            delegate.have_pin_uv_auth_token_result_for_authenticator(
                &self.authenticator,
                result,
                response,
            )
        });
    }

    /// `GetTouch()`, then `next`, unless `next` can no longer reach the
    /// requester.
    fn touch_then(self: &Rc<Self>, next: impl FnOnce(&Rc<Self>) + 'static) {
        let callback = self.defer0(next);
        self.with_authenticator(|authenticator| authenticator.get_touch(callback));
    }

    /// `CollectPIN()` on the delegate. The PIN that the delegate gives is
    /// passed to `on_pin`.
    fn collect_pin(
        self: &Rc<Self>,
        reason: PinEntryReason,
        error: PinEntryError,
        min_pin_length: u32,
        attempts: i32,
        on_pin: fn(&Rc<Self>, Vec<u16>),
    ) {
        let provide_pin = self.defer1(on_pin);
        self.with_delegate(|delegate| {
            delegate.collect_pin(reason, error, min_pin_length, attempts, provide_pin)
        });
    }

    fn obtain_pin_uv_auth_token(self: &Rc<Self>) {
        let (supports_pin_uv_auth_token, user_verification_availability, client_pin_availability) =
            self.auth_options();
        if supports_pin_uv_auth_token
            && user_verification_availability
                == UserVerificationAvailability::SupportedAndConfigured
        {
            // Only try internal UV when the authenticator supports CTAP 2.1
            // pinUvAuthTokens. A 2.0 authenticator can support UV without any
            // token.
            self.obtain_token_from_internal_uv();
            return;
        }

        match client_pin_availability {
            ClientPinAvailability::NotSupported => {
                self.deliver(AuthTokenRequesterResult::PreTouchUnsatisfiableRequest, None);
            }
            ClientPinAvailability::SupportedAndPinSet => {
                if self.options.skip_pin_touch {
                    self.obtain_token_from_pin();
                } else {
                    self.touch_then(Self::obtain_token_from_pin);
                }
            }
            ClientPinAvailability::SupportedButPinNotSet => {
                if self.options.skip_pin_touch {
                    self.obtain_token_from_new_pin();
                } else {
                    self.touch_then(Self::obtain_token_from_new_pin);
                }
            }
        }
    }

    fn obtain_token_from_internal_uv(self: &Rc<Self>) {
        let callback = self.defer2(Self::on_get_uv_retries);
        self.with_authenticator(|authenticator| authenticator.get_uv_retries(callback));
    }

    fn on_get_uv_retries(
        self: &Rc<Self>,
        status: CtapDeviceResponseCode,
        response: Option<RetriesResponse>,
    ) {
        let response = match (status, response) {
            (CtapDeviceResponseCode::Success, Some(response)) => response,
            _ => {
                self.deliver(
                    AuthTokenRequesterResult::PreTouchAuthenticatorResponseInvalid,
                    None,
                );
                return;
            }
        };

        self.internal_uv_locked.set(response.retries == 0);
        if response.retries == 0 {
            // The authenticator was locked before ObtainTokenFromInternalUV().
            // Fall back to PIN if able.
            if self.client_pin_availability() == ClientPinAvailability::SupportedAndPinSet {
                if self.options.skip_pin_touch {
                    self.obtain_token_from_pin();
                } else {
                    self.touch_then(Self::obtain_token_from_pin);
                }
                return;
            }
            self.touch_then(|this| {
                this.notify_authenticator_selected_and_fail_with_result(
                    AuthTokenRequesterResult::PostTouchAuthenticatorInternalUvLock,
                )
            });
            return;
        }

        if self.is_internal_uv_retry.get() {
            let attempts = response.retries;
            self.with_delegate(|delegate| delegate.prompt_for_internal_uv_retry(attempts));
        }
        let callback = self.defer2(Self::on_get_uv_token);
        let permissions = self.options.token_permissions.clone();
        let rp_id = self.options.rp_id.clone();
        self.with_authenticator(|authenticator| {
            authenticator.get_uv_token(permissions, rp_id, callback)
        });
    }

    fn on_get_uv_token(
        self: &Rc<Self>,
        status: CtapDeviceResponseCode,
        response: Option<TokenResponse>,
    ) {
        let expected = matches!(
            status,
            CtapDeviceResponseCode::Ctap2ErrUvInvalid
                | CtapDeviceResponseCode::Ctap2ErrOperationDenied
                | CtapDeviceResponseCode::Ctap2ErrUvBlocked
                | CtapDeviceResponseCode::Success
        );
        if !expected {
            // The request was rejected outright, no touch occurred.
            self.deliver(
                AuthTokenRequesterResult::PreTouchAuthenticatorResponseInvalid,
                None,
            );
            return;
        }

        if !self.notify_authenticator_selected() {
            return;
        }

        match status {
            CtapDeviceResponseCode::Ctap2ErrOperationDenied => {
                // The user explicitly denied the operation on an authenticator
                // with a display.
                self.deliver(
                    AuthTokenRequesterResult::PostTouchAuthenticatorOperationDenied,
                    None,
                );
            }
            CtapDeviceResponseCode::Ctap2ErrUvInvalid => {
                // The attempt failed, but a retry is possible.
                self.is_internal_uv_retry.set(true);
                self.obtain_token_from_internal_uv();
            }
            CtapDeviceResponseCode::Ctap2ErrUvBlocked => {
                // Fall back to PIN if able.
                if self.client_pin_availability() == ClientPinAvailability::SupportedAndPinSet {
                    self.internal_uv_locked.set(true);
                    self.obtain_token_from_pin();
                } else {
                    // This can be returned before the touch if the
                    // authenticator was already locked when GetUvToken() was
                    // called. ObtainTokenFromInternalUV() checked the retries
                    // for that case.
                    self.deliver(
                        AuthTokenRequesterResult::PostTouchAuthenticatorInternalUvLock,
                        None,
                    );
                }
            }
            _ => match response {
                Some(response) => {
                    self.deliver(AuthTokenRequesterResult::Success, Some(response));
                }
                None => {
                    // A success without a response is reported as invalid.
                    self.deliver(
                        AuthTokenRequesterResult::PostTouchAuthenticatorResponseInvalid,
                        None,
                    );
                }
            },
        }
    }

    fn obtain_token_from_pin(self: &Rc<Self>) {
        if !self.notify_authenticator_selected() {
            return;
        }
        let callback = self.defer2(Self::on_get_pin_retries);
        self.with_authenticator(|authenticator| authenticator.get_pin_retries(callback));
    }

    fn on_get_pin_retries(
        self: &Rc<Self>,
        status: CtapDeviceResponseCode,
        response: Option<RetriesResponse>,
    ) {
        let response = match (status, response) {
            (CtapDeviceResponseCode::Success, Some(response)) => response,
            _ => {
                self.deliver(
                    AuthTokenRequesterResult::PostTouchAuthenticatorResponseInvalid,
                    None,
                );
                return;
            }
        };
        if response.retries == 0 {
            self.deliver(
                AuthTokenRequesterResult::PostTouchAuthenticatorPinHardLock,
                None,
            );
            return;
        }
        self.pin_retries.set(response.retries);
        let error = if self.pin_invalid.get() {
            self.pin_invalid.set(false);
            PinEntryError::WrongPin
        } else if self.internal_uv_locked.get() {
            PinEntryError::InternalUvLocked
        } else {
            PinEntryError::NoError
        };
        self.collect_challenge_pin(error);
    }

    /// `CollectPIN(kChallenge, error, ...)` with the retry count and the
    /// minimum length of this authenticator.
    fn collect_challenge_pin(self: &Rc<Self>, error: PinEntryError) {
        let min_pin_length = self.min_pin_length();
        let attempts = self.pin_retries.get();
        self.collect_pin(
            PinEntryReason::Challenge,
            error,
            min_pin_length,
            attempts,
            Self::have_pin,
        );
    }

    fn have_pin(self: &Rc<Self>, pin16: Vec<u16>) {
        let min_pin_length = self.min_pin_length();
        let current_pin = self.current_pin.borrow().clone();
        let error = validate_pin_utf16(
            &pin16,
            min_pin_length,
            current_pin.as_deref().map(str::as_bytes),
        );
        if error != PinEntryError::NoError {
            self.collect_challenge_pin(error);
            return;
        }
        // The PIN is valid UTF-16, so the conversion succeeds. The else branch
        // gives the same result as `validate_pin_utf16` for input that is not.
        let Ok(pin) = String::from_utf16(&pin16) else {
            self.collect_challenge_pin(PinEntryError::InvalidCharacters);
            return;
        };
        self.request_pin_token(pin);
    }

    /// `GetPINToken()` with the PIN and this requester's permissions.
    fn request_pin_token(self: &Rc<Self>, pin: String) {
        let callback_pin = pin.clone();
        let callback = self.defer2(
            move |this: &Rc<Self>,
                  status: CtapDeviceResponseCode,
                  response: Option<TokenResponse>| {
                this.on_get_pin_token(callback_pin, status, response)
            },
        );
        let permissions = self.options.token_permissions.clone();
        let rp_id = self.options.rp_id.clone();
        self.with_authenticator(|authenticator| {
            authenticator.get_pin_token(pin, permissions, rp_id, callback)
        });
    }

    fn on_get_pin_token(
        self: &Rc<Self>,
        pin: String,
        status: CtapDeviceResponseCode,
        response: Option<TokenResponse>,
    ) {
        if status == CtapDeviceResponseCode::Ctap2ErrPinInvalid {
            self.pin_invalid.set(true);
            self.obtain_token_from_pin();
            return;
        }

        if status != CtapDeviceResponseCode::Success {
            let result = match status {
                CtapDeviceResponseCode::Ctap2ErrPinPolicyViolation => {
                    // The user needs to set a new PIN before they can use the
                    // device.
                    *self.current_pin.borrow_mut() = Some(pin);
                    let min_pin_length = self.new_min_pin_length();
                    self.collect_pin(
                        PinEntryReason::Change,
                        PinEntryError::NoError,
                        min_pin_length,
                        0,
                        Self::have_new_pin,
                    );
                    return;
                }
                CtapDeviceResponseCode::Ctap2ErrPinAuthBlocked => {
                    AuthTokenRequesterResult::PostTouchAuthenticatorPinSoftLock
                }
                CtapDeviceResponseCode::Ctap2ErrPinBlocked => {
                    AuthTokenRequesterResult::PostTouchAuthenticatorPinHardLock
                }
                _ => AuthTokenRequesterResult::PostTouchAuthenticatorResponseInvalid,
            };
            self.deliver(result, None);
            return;
        }

        match response {
            Some(response) => self.deliver(AuthTokenRequesterResult::Success, Some(response)),
            None => self.deliver(
                AuthTokenRequesterResult::PostTouchAuthenticatorResponseInvalid,
                None,
            ),
        }
    }

    fn obtain_token_from_new_pin(self: &Rc<Self>) {
        if !self.notify_authenticator_selected() {
            return;
        }
        let min_pin_length = self.new_min_pin_length();
        self.collect_pin(
            PinEntryReason::Set,
            PinEntryError::NoError,
            min_pin_length,
            0,
            Self::have_new_pin,
        );
    }

    /// `CollectPIN` for a new PIN, after a failed check of the last one.
    fn collect_new_pin_again(self: &Rc<Self>, error: PinEntryError) {
        let reason = if self.current_pin.borrow().is_some() {
            PinEntryReason::Change
        } else {
            PinEntryReason::Set
        };
        let min_pin_length = self.new_min_pin_length();
        self.collect_pin(reason, error, min_pin_length, 0, Self::have_new_pin);
    }

    fn have_new_pin(self: &Rc<Self>, pin16: Vec<u16>) {
        let min_pin_length = self.new_min_pin_length();
        let current_pin = self.current_pin.borrow().clone();
        let error = validate_pin_utf16(
            &pin16,
            min_pin_length,
            current_pin.as_deref().map(str::as_bytes),
        );
        if error != PinEntryError::NoError {
            self.collect_new_pin_again(error);
            return;
        }
        // The PIN is valid UTF-16, so the conversion succeeds. The else branch
        // gives the same result as `validate_pin_utf16` for input that is not.
        let Ok(pin) = String::from_utf16(&pin16) else {
            self.collect_new_pin_again(PinEntryError::InvalidCharacters);
            return;
        };

        let callback_pin = pin.clone();
        let callback = self.defer2(
            move |this: &Rc<Self>,
                  status: CtapDeviceResponseCode,
                  response: Option<EmptyResponse>| {
                this.on_set_pin(callback_pin, status, response)
            },
        );
        match current_pin {
            Some(old_pin) => {
                self.with_authenticator(|authenticator| {
                    authenticator.change_pin(&old_pin, &pin, callback)
                });
            }
            None => {
                self.with_authenticator(|authenticator| authenticator.set_pin(&pin, callback));
            }
        }
    }

    fn on_set_pin(
        self: &Rc<Self>,
        pin: String,
        status: CtapDeviceResponseCode,
        _response: Option<EmptyResponse>,
    ) {
        if status != CtapDeviceResponseCode::Success {
            self.deliver(
                AuthTokenRequesterResult::PostTouchAuthenticatorResponseInvalid,
                None,
            );
            return;
        }

        // Having just set the PIN, we need to immediately turn around and use it to
        // get a PIN token.
        self.request_pin_token(pin);
    }

    /// `NotifyAuthenticatorSelected()`: asks the delegate once, and returns
    /// the answer each time after that.
    fn notify_authenticator_selected(self: &Rc<Self>) -> bool {
        if self.authenticator_selected_result.get().is_none() {
            let selected = self.with_delegate(|delegate| {
                delegate.authenticator_selected_for_pin_uv_auth_token(&self.authenticator)
            });
            self.authenticator_selected_result.set(Some(selected));
        }
        self.authenticator_selected_result.get().unwrap_or(false)
    }

    fn notify_authenticator_selected_and_fail_with_result(
        self: &Rc<Self>,
        result: AuthTokenRequesterResult,
    ) {
        if self.notify_authenticator_selected() {
            self.deliver(result, None);
        }
    }
}

#[cfg(test)]
mod tests;
