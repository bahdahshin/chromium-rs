// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/client/common/client_status_observer.h`.
//!
//! `base::CheckedObserver` is not ported. Observers are kept by the caller,
//! in whatever list it uses.

/// Receives the connection status of a client. Every method has an empty
/// default, as in the C++ class.
pub trait ClientStatusObserver {
    /// Called when the connection to the host failed.
    fn on_connection_failed(&mut self) {}

    /// Called when connected to the host.
    fn on_connected(&mut self) {}

    /// Called when the connection to the host is disconnected.
    fn on_disconnected(&mut self) {}

    /// Called when the client instance is being destroyed.
    fn on_client_destroyed(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Recorder {
        calls: Vec<&'static str>,
    }

    impl ClientStatusObserver for Recorder {
        fn on_connected(&mut self) {
            self.calls.push("connected");
        }
    }

    #[test]
    fn default_methods_do_nothing() {
        let mut recorder = Recorder { calls: Vec::new() };
        recorder.on_connection_failed();
        recorder.on_disconnected();
        recorder.on_client_destroyed();
        assert!(recorder.calls.is_empty());

        recorder.on_connected();
        assert_eq!(recorder.calls, ["connected"]);
    }
}
