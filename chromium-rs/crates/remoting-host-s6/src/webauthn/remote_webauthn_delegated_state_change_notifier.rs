// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A state change notifier that calls a closure. Ports
//! `remoting/host/webauthn/remote_webauthn_delegated_state_change_notifier.{h,cc}`.

use remoting_host_s1::webauthn::remote_webauthn_state_change_notifier::RemoteWebAuthnStateChangeNotifier;

/// A [`RemoteWebAuthnStateChangeNotifier`] that simply calls `notify_state_change`
/// when [`RemoteWebAuthnStateChangeNotifier::notify_state_change`] is called.
pub struct RemoteWebAuthnDelegatedStateChangeNotifier {
    notify_state_change: Box<dyn FnMut()>,
}

impl RemoteWebAuthnDelegatedStateChangeNotifier {
    /// Creates the notifier. `notify_state_change` runs on every notification.
    pub fn new(notify_state_change: Box<dyn FnMut()>) -> Self {
        Self {
            notify_state_change,
        }
    }
}

impl RemoteWebAuthnStateChangeNotifier for RemoteWebAuthnDelegatedStateChangeNotifier {
    fn notify_state_change(&mut self) {
        (self.notify_state_change)();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn notify_runs_the_closure_each_time() {
        let count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&count);
        let mut notifier = RemoteWebAuthnDelegatedStateChangeNotifier::new(Box::new(move || {
            counter.set(counter.get() + 1);
        }));
        notifier.notify_state_change();
        notifier.notify_state_change();
        assert_eq!(count.get(), 2);
    }
}
