// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/session_authz_reauthorizer.h` and `.cc`.
//!
//! The C++ reauthorizer runs on the current sequence and reads
//! `base::TimeTicks::Now()`. Here both come from the [`TaskQueue`] that the
//! caller passes: the queue runs the timers, and its clock gives the time.
//!
//! The service client is shared (`Rc<RefCell<..>>`), since the C++ reauthorizer
//! only borrows the client that its owner holds. The reauthorizer is a handle.
//! Its timers and service callbacks hold a `Weak` to its state, so they do
//! nothing once the last handle is dropped, and dropping the state cancels the
//! timer, as destroying the C++ `OneShotTimer` does.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s3::session_authz_service::ReauthorizeHostResponseStruct;
use remoting_base_s3::session_authz_service_client::SessionAuthzServiceClient;
use remoting_host_s9::protocol::authenticator::RejectionDetails;

const MIN_REAUTH_TOKEN_LIFETIME: TimeDelta = TimeDelta::from_minutes(5);
const MIN_REAUTH_RETRY_DURATION: TimeDelta =
    TimeDelta::from_micros(MIN_REAUTH_TOKEN_LIFETIME.in_micros() / 2);
const MAX_REAUTH_RETRY_DURATION: TimeDelta = TimeDelta::from_minutes(10);

/// How long the reauthorizer may stay alive after it reports a failure. Its
/// owner must destroy it by then.
const DESTROY_AFTER_FAILURE: TimeDelta = TimeDelta::from_secs(30);

/// The callback that runs when reauthorization fails: `OnReauthorizationFailedCallback`.
pub type OnReauthorizationFailedCallback = Box<dyn FnOnce(Code, RejectionDetails)>;

/// `ClampSessionReauthTokenLifetime`. A lifetime below the minimum is raised to
/// the minimum. The C++ logs a warning, which is left out.
fn clamp_session_reauth_token_lifetime(session_reauth_token_lifetime: TimeDelta) -> TimeDelta {
    if session_reauth_token_lifetime < MIN_REAUTH_TOKEN_LIFETIME {
        return MIN_REAUTH_TOKEN_LIFETIME;
    }
    session_reauth_token_lifetime
}

/// `GetReauthInterval`: the time until the next reauthorization, which is the
/// time left in the token less the retry duration, that is half the time left,
/// kept between the minimum and the maximum retry duration.
fn get_reauth_interval(reauth_token_expire_time: TimeTicks, now: TimeTicks) -> TimeDelta {
    let token_lifetime = reauth_token_expire_time - now;
    let half = TimeDelta::from_micros(token_lifetime.in_micros() / 2);
    token_lifetime - half.clamp(MIN_REAUTH_RETRY_DURATION, MAX_REAUTH_RETRY_DURATION)
}

/// The state of a reauthorizer, which its timers and callbacks reach through a
/// `Weak`.
struct Shared {
    queue: TaskQueue,
    /// Not owned by the reauthorizer: the owner of the authenticator holds the
    /// client, and it outlives the reauthorizer.
    service_client: Rc<RefCell<Box<dyn SessionAuthzServiceClient>>>,
    session_id: String,
    session_reauth_token: RefCell<String>,
    token_expire_time: Cell<TimeTicks>,
    /// The pending timer, which the C++ `OneShotTimer` keeps.
    timer: Cell<Option<TaskId>>,
    on_reauthorization_failed: RefCell<Option<OnReauthorizationFailedCallback>>,
}

impl Drop for Shared {
    /// Destroying the C++ `OneShotTimer` cancels its task.
    fn drop(&mut self) {
        if let Some(id) = self.timer.take() {
            self.queue.cancel(id);
        }
    }
}

impl Shared {
    /// Starts `timer` for `delay`, replacing the pending one. `run` gets the
    /// state, if it is still alive.
    fn start_timer(self: &Rc<Self>, delay: TimeDelta, run: impl FnOnce(Rc<Shared>) + 'static) {
        if let Some(old) = self.timer.take() {
            self.queue.cancel(old);
        }
        let weak: Weak<Shared> = Rc::downgrade(self);
        let id = self.queue.post_delayed(delay, move || {
            if let Some(shared) = weak.upgrade() {
                run(shared);
            }
        });
        self.timer.set(Some(id));
    }

    /// `ScheduleNextReauth`.
    fn schedule_next_reauth(self: &Rc<Self>) {
        let now = Clock::now_ticks(&self.queue);
        let next_reauth_interval = get_reauth_interval(self.token_expire_time.get(), now);
        self.start_timer(next_reauth_interval, |shared| shared.reauthorize());
    }

    /// `Reauthorize`.
    fn reauthorize(self: &Rc<Self>) {
        let token = self.session_reauth_token.borrow().clone();
        let weak = Rc::downgrade(self);
        self.service_client.borrow_mut().reauthorize_host(
            &token,
            &self.session_id,
            self.token_expire_time.get(),
            Box::new(move |status, response| {
                if let Some(shared) = weak.upgrade() {
                    shared.on_reauthorize_result(&status, response);
                }
            }),
        );
    }

    /// `OnReauthorizeResult`.
    fn on_reauthorize_result(
        self: &Rc<Self>,
        status: &HttpStatus,
        response: Option<ReauthorizeHostResponseStruct>,
    ) {
        if !status.ok() {
            let rejection_details = RejectionDetails::new(
                &format!(
                    "SessionAuthz reauthorization failed with error. Code: {} Message: {}",
                    status.error_code().0,
                    status.error_message()
                ),
                remoting_base_s1::from_here!(),
            );
            self.notify_reauthorization_failed(status.error_code(), rejection_details);
            return;
        }
        let Some(response) = response else {
            // Without a response, the port reports an internal error.
            let rejection_details = RejectionDetails::new(
                "SessionAuthz reauthorization returned no response.",
                remoting_base_s1::from_here!(),
            );
            self.notify_reauthorization_failed(Code::INTERNAL, rejection_details);
            return;
        };
        debug_assert!(response.session_reauth_token_lifetime > TimeDelta::ZERO);
        *self.session_reauth_token.borrow_mut() = response.session_reauth_token;
        let now = Clock::now_ticks(&self.queue);
        self.token_expire_time
            .set(now + clamp_session_reauth_token_lifetime(response.session_reauth_token_lifetime));
        self.schedule_next_reauth();
    }

    /// `NotifyReauthorizationFailed`.
    fn notify_reauthorization_failed(self: &Rc<Self>, error_code: Code, details: RejectionDetails) {
        // Make sure the callback destroys the reauthorizer, which implies that
        // the session is closed. Otherwise, the process stops.
        self.start_timer(DESTROY_AFTER_FAILURE, |_shared| {
            panic!("SessionAuthzReauthorizer is still alive after the reauthorization failure has been notified.");
        });
        let callback = self.on_reauthorization_failed.borrow_mut().take();
        if let Some(callback) = callback {
            callback(error_code, details);
        }
    }
}

/// `SessionAuthzReauthorizer`: reauthorizes the host with the SessionAuthz
/// service, before its session reauthorization token expires. Clones are
/// handles to the same reauthorizer.
#[derive(Clone)]
pub struct SessionAuthzReauthorizer {
    shared: Rc<Shared>,
}

impl SessionAuthzReauthorizer {
    /// Creates a reauthorizer. The C++ takes a raw pointer to the client that
    /// must outlive it, and runs on the current sequence. Here the client is
    /// shared, and `queue` is the sequence that runs the timers.
    pub fn new(
        service_client: Rc<RefCell<Box<dyn SessionAuthzServiceClient>>>,
        session_id: &str,
        session_reauth_token: &str,
        session_reauth_token_lifetime: TimeDelta,
        on_reauthorization_failed: OnReauthorizationFailedCallback,
        queue: TaskQueue,
    ) -> Self {
        let token_expire_time = Clock::now_ticks(&queue)
            + clamp_session_reauth_token_lifetime(session_reauth_token_lifetime);
        Self {
            shared: Rc::new(Shared {
                queue,
                service_client,
                session_id: session_id.to_string(),
                session_reauth_token: RefCell::new(session_reauth_token.to_string()),
                token_expire_time: Cell::new(token_expire_time),
                timer: Cell::new(None),
                on_reauthorization_failed: RefCell::new(Some(on_reauthorization_failed)),
            }),
        }
    }

    /// Starts the reauthorization timer.
    pub fn start(&self) {
        self.shared.schedule_next_reauth();
    }

    /// The current session reauthorization token. The C++ returns a reference,
    /// and this returns a copy, since the token changes on reauthorization.
    pub fn session_reauth_token(&self) -> String {
        self.shared.session_reauth_token.borrow().clone()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use net_http_s1::http_status_code::HttpStatusCode;
    use remoting_base_s3::session_authz_service_client::ReauthorizeHostCallback;

    use super::*;

    const K_SESSION_ID: &str = "fake_session_id";
    const K_INITIAL_REAUTH_TOKEN: &str = "fake_initial_reauth_token";

    fn initial_token_lifetime() -> TimeDelta {
        TimeDelta::from_minutes(10)
    }

    /// The reply of the fake service to one `ReauthorizeHost` call.
    enum Reply {
        Ok(&'static str, TimeDelta),
        Forbidden,
    }

    /// A `ReauthorizeHost` call that the fake received.
    #[derive(Clone, Debug, PartialEq)]
    struct Call {
        session_reauth_token: String,
        session_id: String,
        token_expire_time: TimeTicks,
    }

    /// The fake of `MockSessionAuthzServiceClient`, which only reauthorizes. It
    /// records each call and answers it with the next queued reply. The C++
    /// mock is set up with `EXPECT_CALL`, and the tests check the same calls at
    /// the same times.
    #[derive(Default)]
    struct FakeClient {
        calls: Rc<RefCell<Vec<Call>>>,
        replies: Rc<RefCell<VecDeque<Reply>>>,
    }

    impl SessionAuthzServiceClient for FakeClient {
        fn generate_host_token(
            &mut self,
            _callback: remoting_base_s3::session_authz_service_client::GenerateHostTokenCallback,
        ) {
            unreachable!("the reauthorizer does not generate host tokens");
        }

        fn verify_session_token(
            &mut self,
            _session_token: &str,
            _callback: remoting_base_s3::session_authz_service_client::VerifySessionTokenCallback,
        ) {
            unreachable!("the reauthorizer does not verify session tokens");
        }

        fn reauthorize_host(
            &mut self,
            session_reauth_token: &str,
            session_id: &str,
            token_expire_time: TimeTicks,
            callback: ReauthorizeHostCallback,
        ) {
            self.calls.borrow_mut().push(Call {
                session_reauth_token: session_reauth_token.to_string(),
                session_id: session_id.to_string(),
                token_expire_time,
            });
            let reply = self
                .replies
                .borrow_mut()
                .pop_front()
                .unwrap_or_else(|| panic!("ReauthorizeHost was called with no reply queued"));
            match reply {
                Reply::Ok(token, lifetime) => callback(
                    HttpStatus::from_http_status_code(HttpStatusCode::HTTP_OK),
                    Some(ReauthorizeHostResponseStruct {
                        session_reauth_token: token.to_string(),
                        session_reauth_token_lifetime: lifetime,
                    }),
                ),
                Reply::Forbidden => callback(
                    HttpStatus::from_http_status_code(HttpStatusCode::HTTP_FORBIDDEN),
                    None,
                ),
            }
        }
    }

    /// The test fixture: a reauthorizer over the fake client, and the failure
    /// callback that records the code and drops the reauthorizer, as the C++
    /// `ResetReauthorizer()` does.
    struct Fixture {
        queue: TaskQueue,
        client: Rc<RefCell<Box<dyn SessionAuthzServiceClient>>>,
        calls: Rc<RefCell<Vec<Call>>>,
        replies: Rc<RefCell<VecDeque<Reply>>>,
        failures: Rc<RefCell<Vec<Code>>>,
        reauthorizer: Rc<RefCell<Option<SessionAuthzReauthorizer>>>,
    }

    impl Fixture {
        fn new() -> Self {
            let fake = FakeClient::default();
            let calls = fake.calls.clone();
            let replies = fake.replies.clone();
            let fixture = Self {
                queue: TaskQueue::default(),
                client: Rc::new(RefCell::new(Box::new(fake))),
                calls,
                replies,
                failures: Rc::new(RefCell::new(Vec::new())),
                reauthorizer: Rc::new(RefCell::new(None)),
            };
            fixture.initialize(initial_token_lifetime());
            fixture
        }

        /// `InitializeReauthorizer`: replaces the reauthorizer and starts it.
        fn initialize(&self, lifetime: TimeDelta) {
            let failures = self.failures.clone();
            let slot = self.reauthorizer.clone();
            let on_failed: OnReauthorizationFailedCallback = Box::new(move |code, _details| {
                failures.borrow_mut().push(code);
                // The C++ `ResetReauthorizer()`: destroys the reauthorizer.
                let dropped = slot.borrow_mut().take();
                drop(dropped);
            });
            let reauthorizer = SessionAuthzReauthorizer::new(
                self.client.clone(),
                K_SESSION_ID,
                K_INITIAL_REAUTH_TOKEN,
                lifetime,
                on_failed,
                self.queue.clone(),
            );
            reauthorizer.start();
            // Replacing the previous reauthorizer destroys it, which cancels its timer.
            *self.reauthorizer.borrow_mut() = Some(reauthorizer);
        }

        /// `initial_token_expire_time_ = Now() + lifetime`. Not clamped, as in
        /// the C++ test.
        fn reauth_expire_time(&self, lifetime: TimeDelta) -> TimeTicks {
            self.queue.now_ticks() + lifetime
        }

        fn fast_forward_by(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }

        fn push_reply(&self, reply: Reply) {
            self.replies.borrow_mut().push_back(reply);
        }

        fn calls(&self) -> Vec<Call> {
            self.calls.borrow().clone()
        }
    }

    #[test]
    fn multiple_successful_reauths() {
        let fixture = Fixture::new();
        let initial_expire = fixture.reauth_expire_time(initial_token_lifetime());
        // Reauth is not triggered before half of the token lifetime has passed
        // for a token with a lifetime of 10 minutes.
        fixture.fast_forward_by(
            TimeDelta::from_micros(initial_token_lifetime().in_micros() / 2)
                - TimeDelta::from_secs(10),
        );
        assert!(fixture.calls().is_empty());

        // Reauth is triggered now.
        fixture.push_reply(Reply::Ok(
            "fake_second_reauth_token",
            TimeDelta::from_minutes(8),
        ));
        fixture.fast_forward_by(TimeDelta::from_secs(10));
        assert_eq!(
            fixture.calls(),
            vec![Call {
                session_reauth_token: K_INITIAL_REAUTH_TOKEN.to_string(),
                session_id: K_SESSION_ID.to_string(),
                token_expire_time: initial_expire,
            }]
        );

        fixture.fast_forward_by(TimeDelta::from_minutes(4) - TimeDelta::from_secs(10));
        assert_eq!(fixture.calls().len(), 1);

        fixture.push_reply(Reply::Ok(
            "fake_third_reauth_token",
            TimeDelta::from_minutes(6),
        ));
        fixture.fast_forward_by(TimeDelta::from_secs(10));
        let calls = fixture.calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1].session_reauth_token, "fake_second_reauth_token");
        assert!(fixture.failures.borrow().is_empty());
    }

    #[test]
    fn reauth_failed_with_nonretriable_error_closes_session() {
        let fixture = Fixture::new();
        let initial_expire = fixture.reauth_expire_time(initial_token_lifetime());
        fixture.push_reply(Reply::Forbidden);
        fixture.fast_forward_by(TimeDelta::from_micros(
            initial_token_lifetime().in_micros() / 2,
        ));
        assert_eq!(
            fixture.calls(),
            vec![Call {
                session_reauth_token: K_INITIAL_REAUTH_TOKEN.to_string(),
                session_id: K_SESSION_ID.to_string(),
                token_expire_time: initial_expire,
            }]
        );
        assert_eq!(*fixture.failures.borrow(), vec![Code::PERMISSION_DENIED]);
        assert!(fixture.reauthorizer.borrow().is_none());
    }

    #[test]
    fn max_reauth_retry_duration_applied() {
        let fixture = Fixture::new();
        // Initialize the reauthorizer with a token lifetime of 1 hour. The
        // 10-minute reauthorizer is replaced and must not fire.
        fixture.initialize(TimeDelta::from_minutes(60));
        let initial_expire = fixture.reauth_expire_time(TimeDelta::from_minutes(60));

        // Reauth is not triggered before the maximum reauth refresh duration.
        fixture.fast_forward_by(TimeDelta::from_minutes(50) - TimeDelta::from_secs(10));
        assert!(fixture.calls().is_empty());

        // Reauth is triggered and includes a 30 minute token.
        fixture.push_reply(Reply::Ok(
            "fake_second_reauth_token",
            TimeDelta::from_minutes(30),
        ));
        fixture.fast_forward_by(TimeDelta::from_secs(10));
        assert_eq!(
            fixture.calls(),
            vec![Call {
                session_reauth_token: K_INITIAL_REAUTH_TOKEN.to_string(),
                session_id: K_SESSION_ID.to_string(),
                token_expire_time: initial_expire,
            }]
        );

        fixture.fast_forward_by(TimeDelta::from_minutes(20) - TimeDelta::from_secs(10));
        assert_eq!(fixture.calls().len(), 1);

        fixture.push_reply(Reply::Ok(
            "fake_third_reauth_token",
            TimeDelta::from_minutes(60),
        ));
        fixture.fast_forward_by(TimeDelta::from_secs(10));
        let calls = fixture.calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1].session_reauth_token, "fake_second_reauth_token");
    }

    #[test]
    fn min_reauth_retry_duration_applied() {
        let fixture = Fixture::new();
        // Initialize the reauthorizer with a token lifetime of 4 minutes (below
        // the minimum of 5 minutes).
        fixture.initialize(TimeDelta::from_minutes(4));
        // The minimum expire time is actually 2 1/2 minutes.
        let actual_token_expire_time = TimeDelta::from_minutes(2) + TimeDelta::from_secs(30);

        // Reauth is not triggered after 1/2 of the token lifetime and just before
        // the minimum reauth refresh duration.
        fixture.fast_forward_by(actual_token_expire_time - TimeDelta::from_secs(10));
        assert!(fixture.calls().is_empty());

        // Reauth is triggered and the second response includes a 30 minute token.
        fixture.push_reply(Reply::Ok(
            "fake_second_reauth_token",
            TimeDelta::from_minutes(30),
        ));
        fixture.fast_forward_by(TimeDelta::from_secs(10));
        let calls = fixture.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].session_reauth_token, K_INITIAL_REAUTH_TOKEN);
    }
}
