// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/base/histograms.h` and `histograms.cc`.
//!
//! The client name is process-wide state. It is kept in a `Mutex`, as the
//! C++ keeps it behind a lock. The warning that the C++ logs when a second
//! client name is set is not written: the crate has no logging.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// The state of `g_client_name` and `g_multiple_client_names_set`.
#[derive(Debug, Default)]
struct ClientNameState {
    client_name: Option<&'static str>,
    multiple_client_names_set: bool,
}

impl ClientNameState {
    /// The body of `SetClientNameForMetrics`.
    fn set(&mut self, client_name: &'static str) {
        // Only warn once.
        if self.multiple_client_names_set {
            return;
        }
        // If a different name is set, return nullptr from now on.
        if let Some(old_client_name) = self.client_name {
            if old_client_name != client_name {
                self.client_name = None;
                self.multiple_client_names_set = true;
                return;
            }
        }
        // If the client name is being set for the first time, store it.
        if self.client_name.is_none() {
            self.client_name = Some(client_name);
        }
    }
}

static CLIENT_NAME: Mutex<ClientNameState> = Mutex::new(ClientNameState {
    client_name: None,
    multiple_client_names_set: false,
});

/// `GetClientNameLock`.
fn client_name_lock() -> MutexGuard<'static, ClientNameState> {
    CLIENT_NAME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `SetClientNameForMetrics`. The first name is kept. A different name later
/// makes `get_client_name_for_metrics` return `None` from then on.
pub fn set_client_name_for_metrics(client_name: &'static str) {
    client_name_lock().set(client_name);
}

/// `GetClientNameForMetrics`.
pub fn get_client_name_for_metrics() -> Option<&'static str> {
    client_name_lock().client_name
}

#[cfg(test)]
mod tests {
    use super::ClientNameState;

    #[test]
    fn first_name_is_kept_and_same_name_is_accepted() {
        let mut state = ClientNameState::default();
        assert_eq!(state.client_name, None);
        state.set("Viz");
        assert_eq!(state.client_name, Some("Viz"));
        state.set("Viz");
        assert_eq!(state.client_name, Some("Viz"));
        assert!(!state.multiple_client_names_set);
    }

    #[test]
    fn different_name_disables_the_name_for_good() {
        let mut state = ClientNameState::default();
        state.set("Viz");
        state.set("Renderer");
        assert_eq!(state.client_name, None);
        assert!(state.multiple_client_names_set);
        state.set("Viz");
        assert_eq!(state.client_name, None);
    }
}
