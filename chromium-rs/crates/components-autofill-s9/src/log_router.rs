// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/logging/log_router.{h,cc}` and
//! `components/autofill/core/browser/logging/log_receiver.h`.
//!
//! Neither header is ported by another crate. This is the part of the router
//! that the log managers and their tests use: registration, the notifications
//! about the availability of logging, and the delivery of entries. The
//! `TextLogReceiver` of the C++ (`LogToTerminal()`) is not ported.
//!
//! The C++ observer lists hold raw pointers. Here the router holds `Weak`
//! references, so a receiver or manager that has been dropped is no longer
//! reached. The C++ requires the objects to unregister before they are
//! destroyed, which the managers do in their `Drop`.

use crate::log_manager::RoutingLogManager;
use chromium_base::value::Dict;
use components_autofill_s3::logging::log_buffer::LogBuffer;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `LogReceiver`: receives the entries that a [`LogRouter`] routes to it.
pub trait LogReceiver {
    /// `LogEntry(const base::DictValue& entry)`.
    fn log_entry(&self, entry: &Dict);
}

/// `LogRouter`: stands between the managers and the receivers. Managers are
/// told when logging starts or stops being possible, and receivers are sent
/// the logs.
#[derive(Default)]
pub struct LogRouter {
    managers: RefCell<Vec<Weak<dyn RoutingLogManager>>>,
    receivers: RefCell<Vec<Weak<dyn LogReceiver>>>,
}

/// The ASCII whitespace of `base::TRIM_WHITESPACE` for `std::string`.
fn is_ascii_whitespace(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | ' ')
}

impl LogRouter {
    /// `LogRouter()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `CreateEntryForText(text)`: a JSON entry that can be fed into the logger.
    /// Each non-empty line of `text`, with its surrounding whitespace removed,
    /// becomes a line of a `div`.
    pub fn create_entry_for_text(text: &str) -> Dict {
        let mut buffer = LogBuffer::with_active(true);
        buffer.tag("div");
        for line in text
            .split('\n')
            .map(|piece| piece.trim_matches(is_ascii_whitespace))
            .filter(|piece| !piece.is_empty())
        {
            buffer.text(line).br();
        }
        buffer.ctag();
        // An active buffer with a closed `div` always has a result.
        buffer.retrieve_result().unwrap_or_default()
    }

    /// `ProcessLog(const std::string& text)`.
    pub fn process_log_text(&self, text: &str) {
        self.process_log(&Self::create_entry_for_text(text));
    }

    /// `ProcessLog(const base::DictValue& node)`: sends `node` to every
    /// receiver. Only call it when there are receivers, as the C++ DCHECK says.
    pub fn process_log(&self, node: &Dict) {
        debug_assert!(self.has_receivers());
        for receiver in self.live_receivers() {
            receiver.log_entry(node);
        }
    }

    /// `HasReceivers()`: whether there are receivers registered.
    pub fn has_receivers(&self) -> bool {
        self.receivers
            .borrow()
            .iter()
            .any(|receiver| receiver.strong_count() > 0)
    }

    /// `RegisterManager(manager)`: adds `manager` to the observers and returns
    /// whether there are receivers. Safe to call from the constructor of the
    /// manager, because the router does not call the manager.
    pub fn register_manager(&self, manager: Weak<dyn RoutingLogManager>) -> bool {
        self.managers.borrow_mut().push(manager);
        self.has_receivers()
    }

    /// `UnregisterManager(manager)`. The manager is identified by the address
    /// of its object, since it may already be dropped when this is called.
    pub fn unregister_manager(&self, manager_address: *const ()) {
        let mut managers = self.managers.borrow_mut();
        let position = managers
            .iter()
            .position(|manager| manager.as_ptr() as *const () == manager_address);
        debug_assert!(position.is_some(), "the manager is not registered");
        if let Some(index) = position {
            managers.remove(index);
        }
    }

    /// `RegisterReceiver(receiver)`. If this is the first receiver, the managers
    /// are told that logging is possible.
    pub fn register_receiver(&self, receiver: &Rc<dyn LogReceiver>) {
        if !self.has_receivers() {
            for manager in self.live_managers() {
                manager.on_log_router_availability_changed(true);
            }
        }
        self.receivers.borrow_mut().push(Rc::downgrade(receiver));
    }

    /// `UnregisterReceiver(receiver)`. If this was the last receiver, the
    /// managers are told that logging is not possible.
    pub fn unregister_receiver(&self, receiver: &Rc<dyn LogReceiver>) {
        let address = Rc::as_ptr(receiver) as *const ();
        {
            let mut receivers = self.receivers.borrow_mut();
            let position = receivers
                .iter()
                .position(|candidate| candidate.as_ptr() as *const () == address);
            debug_assert!(position.is_some(), "the receiver is not registered");
            if let Some(index) = position {
                receivers.remove(index);
            }
        }
        if !self.has_receivers() {
            for manager in self.live_managers() {
                manager.on_log_router_availability_changed(false);
            }
        }
    }

    /// The managers that are still alive. The list is copied, so that a manager
    /// may register or unregister while it is notified.
    fn live_managers(&self) -> Vec<Rc<dyn RoutingLogManager>> {
        self.managers
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }

    /// The receivers that are still alive, copied as in [`Self::live_managers`].
    fn live_receivers(&self) -> Vec<Rc<dyn LogReceiver>> {
        self.receivers
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_entry_for_text_has_one_line_per_nonempty_line() {
        let entry = LogRouter::create_entry_for_text("  first \n\n\tsecond\r\n");
        assert_eq!(entry.get("type").and_then(|v| v.as_str()), Some("element"));
        assert_eq!(entry.get("value").and_then(|v| v.as_str()), Some("div"));
    }
}
