// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Provides the local session policies. Ports
//! `remoting/base/local_session_policies_provider.{h,cc}`.

use chromium_base::observers::{CallbackList, Subscription};

use crate::session_policies::SessionPolicies;

/// Called with the new policies when the local policies change.
pub type LocalPoliciesChangedCallback = Box<dyn Fn(&SessionPolicies)>;

/// Holds the local policies and tells subscribers when they change.
pub struct LocalSessionPoliciesProvider {
    /// Whether to notify subscribers when the policies change. Used for admin
    /// sessions on ChromeOS, which keep their initial policies.
    send_policy_change_notifications: bool,
    /// The policies read from the local machine.
    local_policies: SessionPolicies,
    /// Shared, so that a holder of a shared reference can add subscribers.
    local_policies_changed_callbacks: CallbackList<SessionPolicies>,
}

impl Default for LocalSessionPoliciesProvider {
    fn default() -> Self {
        Self {
            send_policy_change_notifications: true,
            local_policies: SessionPolicies::default(),
            local_policies_changed_callbacks: CallbackList::default(),
        }
    }
}

impl LocalSessionPoliciesProvider {
    /// Calls `callback` whenever the local policies change, unless
    /// notifications are off. The callback is removed when the subscription is
    /// dropped. Takes `&self`, as the C++ method is `const`.
    pub fn add_local_policies_changed_callback(
        &self,
        callback: LocalPoliciesChangedCallback,
    ) -> Subscription {
        self.local_policies_changed_callbacks.add(callback)
    }

    /// The local policies.
    pub fn get_local_policies(&self) -> &SessionPolicies {
        &self.local_policies
    }

    /// Sets the local policies. If they equal the current policies, nothing is
    /// notified.
    pub fn set_local_policies(&mut self, policies: &SessionPolicies) {
        if *policies == self.local_policies {
            return;
        }
        self.local_policies = policies.clone();
        if self.send_policy_change_notifications {
            self.local_policies_changed_callbacks
                .notify(&self.local_policies);
        }
    }

    /// Sets whether to notify subscribers when the local policies change.
    pub fn send_policy_change_notifications(&mut self, send_notifications: bool) {
        self.send_policy_change_notifications = send_notifications;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::time::TimeDelta;

    use super::*;

    /// Records every policy set that the callback is called with.
    fn recording_callback() -> (
        Rc<RefCell<Vec<SessionPolicies>>>,
        LocalPoliciesChangedCallback,
    ) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let recorder = calls.clone();
        let callback: LocalPoliciesChangedCallback = Box::new(move |policies: &SessionPolicies| {
            recorder.borrow_mut().push(policies.clone())
        });
        (calls, callback)
    }

    #[test]
    fn provide_empty_policies_by_default() {
        let provider = LocalSessionPoliciesProvider::default();
        assert_eq!(*provider.get_local_policies(), SessionPolicies::default());
    }

    #[test]
    fn policies_changed_update_policies_and_notify_callbacks() {
        let mut provider = LocalSessionPoliciesProvider::default();
        let (calls, callback) = recording_callback();
        let _subscription = provider.add_local_policies_changed_callback(callback);

        let new_policies = SessionPolicies {
            maximum_session_duration: Some(TimeDelta::from_hours(10)),
            ..SessionPolicies::default()
        };
        provider.set_local_policies(&new_policies);
        assert_eq!(*calls.borrow(), vec![new_policies.clone()]);
        assert_eq!(*provider.get_local_policies(), new_policies);
    }

    #[test]
    fn policies_not_changed_callbacks_not_notified() {
        let mut provider = LocalSessionPoliciesProvider::default();
        let new_policies = SessionPolicies {
            maximum_session_duration: Some(TimeDelta::from_hours(10)),
            ..SessionPolicies::default()
        };
        provider.set_local_policies(&new_policies);

        let (calls, callback) = recording_callback();
        let _subscription = provider.add_local_policies_changed_callback(callback);
        provider.set_local_policies(&new_policies);
        assert!(calls.borrow().is_empty());
    }

    #[test]
    fn subscription_discarded_callback_no_longer_notified() {
        let mut provider = LocalSessionPoliciesProvider::default();
        let (calls, callback) = recording_callback();
        let subscription = provider.add_local_policies_changed_callback(callback);
        drop(subscription);

        let new_policies = SessionPolicies {
            maximum_session_duration: Some(TimeDelta::from_hours(10)),
            ..SessionPolicies::default()
        };
        provider.set_local_policies(&new_policies);
        assert!(calls.borrow().is_empty());
    }
}
