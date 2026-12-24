// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Service availability events and reply decoding.

/// Receives events about the Cicerone service. Each method has a default that
/// does nothing, as in the C++ `CiceroneClient::Observer`.
pub trait ServiceObserver {
    /// Called when the Cicerone service exits.
    fn service_stopped(&mut self) {}

    /// Called when the Cicerone service starts or restarts.
    fn service_started(&mut self) {}
}

/// Handles a change of the owner of the Cicerone bus name, as
/// `NameOwnerChangedReceived` does.
///
/// An empty `old_owner` means the name had no owner before. An empty
/// `new_owner` means it has none now. If both are set, both events are sent,
/// stop first.
pub fn name_owner_changed(
    old_owner: &str,
    new_owner: &str,
    observers: &mut [&mut dyn ServiceObserver],
) {
    if !old_owner.is_empty() {
        for observer in observers.iter_mut() {
            observer.service_stopped();
        }
    }
    if !new_owner.is_empty() {
        for observer in observers.iter_mut() {
            observer.service_started();
        }
    }
}

/// Decodes the reply of a call, as `OnDBusProtoResponse` does.
///
/// Returns `None` when there is no reply (the call failed or timed out), and
/// also when the reply does not decode. Otherwise returns the decoded value.
/// `decode` is the caller's protobuf parser.
pub fn decode_reply<R>(reply: Option<&[u8]>, decode: impl FnOnce(&[u8]) -> Option<R>) -> Option<R> {
    decode(reply?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Recorder {
        events: Vec<&'static str>,
    }

    impl ServiceObserver for Recorder {
        fn service_stopped(&mut self) {
            self.events.push("stopped");
        }
        fn service_started(&mut self) {
            self.events.push("started");
        }
    }

    #[test]
    fn owner_gone_only_sends_stopped() {
        let mut r = Recorder::default();
        name_owner_changed(":1.5", "", &mut [&mut r]);
        assert_eq!(r.events, vec!["stopped"]);
    }

    #[test]
    fn owner_appeared_only_sends_started() {
        let mut r = Recorder::default();
        name_owner_changed("", ":1.6", &mut [&mut r]);
        assert_eq!(r.events, vec!["started"]);
    }

    #[test]
    fn owner_replaced_sends_stopped_then_started() {
        let mut r = Recorder::default();
        name_owner_changed(":1.5", ":1.6", &mut [&mut r]);
        assert_eq!(r.events, vec!["stopped", "started"]);
    }

    #[test]
    fn no_owner_before_or_after_sends_nothing() {
        let mut r = Recorder::default();
        name_owner_changed("", "", &mut [&mut r]);
        assert!(r.events.is_empty());
    }

    #[test]
    fn every_observer_gets_each_event() {
        let mut a = Recorder::default();
        let mut b = Recorder::default();
        name_owner_changed(":1.5", ":1.6", &mut [&mut a, &mut b]);
        assert_eq!(a.events, vec!["stopped", "started"]);
        assert_eq!(b.events, vec!["stopped", "started"]);
    }

    #[test]
    fn missing_reply_decodes_to_none_without_parsing() {
        let mut parsed = false;
        let out: Option<u32> = decode_reply(None, |_| {
            parsed = true;
            Some(7)
        });
        assert_eq!(out, None);
        assert!(!parsed);
    }

    #[test]
    fn reply_that_fails_to_decode_is_none() {
        let out: Option<u32> = decode_reply(Some(&[1, 2]), |_| None);
        assert_eq!(out, None);
    }

    #[test]
    fn reply_that_decodes_is_passed_through() {
        let out = decode_reply(Some(&[9]), |bytes| bytes.first().copied());
        assert_eq!(out, Some(9));
    }
}
