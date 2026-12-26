// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/bio/enroller.h` and `device/fido/bio/enroller.cc`: the
//! enrollment of a fingerprint, which asks the authenticator for samples until
//! the template is complete.
//!
//! The C++ class calls its delegate and its authenticator from inside its own
//! callbacks. Here every method first changes the state, and returns the calls
//! to make as a list of [`Action`]s. The caller runs them after the borrow of
//! the enroller has ended, so a delegate that calls back into the enroller does
//! not find it borrowed. The authenticator must deliver the callbacks of a
//! request after the method that made the request has returned.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use device_fido_s1::fido_constants::CtapDeviceResponseCode;
use device_fido_s3::pin::TokenResponse;
use device_fido_s7::bio_enrollment::{BioEnrollmentResponse, BioEnrollmentSampleStatus};
use device_fido_s7::fido_authenticator::FidoAuthenticator;

/// `BioEnroller::Delegate`.
pub trait BioEnrollerDelegate {
    /// `OnSampleCollected()`: the authenticator has collected a sample. It does
    /// not mean success.
    fn on_sample_collected(&mut self, status: BioEnrollmentSampleStatus, samples_remaining: i32);

    /// `OnEnrollmentDone()`. `template_id` is `None` if the enrollment was
    /// cancelled.
    fn on_enrollment_done(&mut self, template_id: Option<Vec<u8>>);

    /// `OnEnrollmentError()`.
    fn on_enrollment_error(&mut self, status: CtapDeviceResponseCode);
}

/// The state of an enrollment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    InProgress,
    Cancelled,
    Done,
}

/// A call to make after the borrow of a [`BioEnroller`] has ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// `delegate_->OnSampleCollected(status, samples_remaining)`.
    SampleCollected(BioEnrollmentSampleStatus, i32),
    /// `delegate_->OnEnrollmentDone(template_id)`.
    EnrollmentDone(Option<Vec<u8>>),
    /// `delegate_->OnEnrollmentError(status)`.
    EnrollmentError(CtapDeviceResponseCode),
    /// `authenticator_->BioEnrollFingerprint(token_, template_id_, ...)`.
    RequestSample(Option<Vec<u8>>),
    /// `authenticator_->BioEnrollCancel(...)`.
    RequestCancelEnrollment,
    /// `authenticator_->Cancel()`.
    CancelAuthenticator,
}

/// `BioEnroller`: enrolls a fingerprint in an authenticator.
pub struct BioEnroller<K> {
    state: State,
    delegate: Rc<RefCell<dyn BioEnrollerDelegate>>,
    authenticator: Rc<RefCell<dyn FidoAuthenticator<Key = K>>>,
    token: TokenResponse,
    template_id: Option<Vec<u8>>,
    weak_self: Weak<RefCell<Self>>,
}

impl<K: 'static> BioEnroller<K> {
    /// `BioEnroller(Delegate*, FidoAuthenticator*, pin::TokenResponse)`: starts
    /// the enrollment, by asking the authenticator for the first sample.
    pub fn start(
        delegate: Rc<RefCell<dyn BioEnrollerDelegate>>,
        authenticator: Rc<RefCell<dyn FidoAuthenticator<Key = K>>>,
        token: TokenResponse,
    ) -> Rc<RefCell<Self>> {
        let enroller = Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                state: State::InProgress,
                delegate,
                authenticator,
                token,
                template_id: None,
                weak_self: weak.clone(),
            })
        });
        run_actions(&enroller, vec![Action::RequestSample(None)]);
        enroller
    }

    /// `Cancel()`: attempts to cancel the enrollment. It does nothing if the
    /// enrollment is done. Otherwise the delegate gets `OnEnrollmentDone`.
    pub fn cancel(this: &Rc<RefCell<Self>>) {
        let actions = this.borrow_mut().cancel_actions();
        run_actions(this, actions);
    }

    /// `token()`.
    pub fn token(&self) -> TokenResponse {
        self.token.clone()
    }

    /// `authenticator()`.
    pub fn authenticator(&self) -> Rc<RefCell<dyn FidoAuthenticator<Key = K>>> {
        self.authenticator.clone()
    }

    /// The state change of `Cancel()`, and the call that it makes.
    fn cancel_actions(&mut self) -> Vec<Action> {
        if self.state == State::Done {
            return Vec::new();
        }
        self.state = State::Cancelled;
        vec![Action::CancelAuthenticator]
    }

    /// `FinishWithError()`.
    fn finish_with_error(&mut self, status: CtapDeviceResponseCode) -> Vec<Action> {
        self.state = State::Done;
        vec![Action::EnrollmentError(status)]
    }

    /// `FinishSuccessfully()`.
    fn finish_successfully(&mut self, template_id: Option<Vec<u8>>) -> Vec<Action> {
        self.state = State::Done;
        vec![Action::EnrollmentDone(template_id)]
    }

    /// `OnEnrollResponse()`: the answer of the authenticator to a sample
    /// request, or to the enrollment.
    pub fn on_enroll_response(
        &mut self,
        status: CtapDeviceResponseCode,
        response: Option<BioEnrollmentResponse>,
    ) -> Vec<Action> {
        if self.state == State::Cancelled {
            if status == CtapDeviceResponseCode::Success
                && response.as_ref().and_then(|r| r.remaining_samples) == Some(0)
            {
                // Despite being cancelled, the last request succeeded and the
                // fingerprint was enrolled.
                let template_id = self.template_id.take();
                return self.finish_successfully(template_id);
            }
            return vec![Action::RequestCancelEnrollment];
        }

        if status != CtapDeviceResponseCode::Success {
            return self.finish_with_error(status);
        }

        let Some(response) = response else {
            return self.finish_with_error(CtapDeviceResponseCode::Ctap2ErrInvalidCbor);
        };
        let (Some(last_status), Some(remaining_samples)) =
            (response.last_status, response.remaining_samples)
        else {
            return self.finish_with_error(CtapDeviceResponseCode::Ctap2ErrInvalidCbor);
        };

        if self.template_id.is_none() {
            match response.template_id {
                // The templateId field is required in the first response of each
                // enrollment.
                None => return self.finish_with_error(CtapDeviceResponseCode::Ctap2ErrInvalidCbor),
                Some(template_id) => self.template_id = Some(template_id),
            }
        }

        let mut actions = Vec::new();
        // Filter out "no user activity" statuses.
        if last_status != BioEnrollmentSampleStatus::NoUserActivity {
            actions.push(Action::SampleCollected(
                last_status,
                i32::from(remaining_samples),
            ));
        }

        if remaining_samples == 0 {
            let template_id = self.template_id.take();
            actions.extend(self.finish_successfully(template_id));
            return actions;
        }

        // Request a new sample.
        actions.push(Action::RequestSample(self.template_id.clone()));
        actions
    }

    /// `OnEnrollCancelled()`: the answer to the cancel request. The enrollment
    /// is done, without a template.
    pub fn on_enroll_cancelled(&mut self) -> Vec<Action> {
        self.finish_successfully(None)
    }
}

/// Runs the calls that a state change returned, without the borrow of the
/// enroller. The callbacks that the calls pass on hold a `Weak` reference to
/// the enroller, as the C++ code binds `GetWeakPtr()`.
fn run_actions<K: 'static>(this: &Rc<RefCell<BioEnroller<K>>>, actions: Vec<Action>) {
    for action in actions {
        match action {
            Action::SampleCollected(status, samples_remaining) => {
                let delegate = this.borrow().delegate.clone();
                delegate
                    .borrow_mut()
                    .on_sample_collected(status, samples_remaining);
            }
            Action::EnrollmentDone(template_id) => {
                let delegate = this.borrow().delegate.clone();
                delegate.borrow_mut().on_enrollment_done(template_id);
            }
            Action::EnrollmentError(status) => {
                let delegate = this.borrow().delegate.clone();
                delegate.borrow_mut().on_enrollment_error(status);
            }
            Action::RequestSample(template_id) => {
                let (authenticator, token, weak) = {
                    let enroller = this.borrow();
                    (
                        enroller.authenticator.clone(),
                        enroller.token.clone(),
                        enroller.weak_self.clone(),
                    )
                };
                authenticator.borrow_mut().bio_enroll_fingerprint(
                    &token,
                    template_id,
                    Box::new(move |status, response| {
                        if let Some(enroller) = weak.upgrade() {
                            let actions =
                                enroller.borrow_mut().on_enroll_response(status, response);
                            run_actions(&enroller, actions);
                        }
                    }),
                );
            }
            Action::RequestCancelEnrollment => {
                let (authenticator, weak) = {
                    let enroller = this.borrow();
                    (enroller.authenticator.clone(), enroller.weak_self.clone())
                };
                authenticator.borrow_mut().bio_enroll_cancel(Box::new(
                    move |_status, _response| {
                        if let Some(enroller) = weak.upgrade() {
                            let actions = enroller.borrow_mut().on_enroll_cancelled();
                            run_actions(&enroller, actions);
                        }
                    },
                ));
            }
            Action::CancelAuthenticator => {
                let authenticator = this.borrow().authenticator.clone();
                authenticator.borrow_mut().cancel();
            }
        }
    }
}
