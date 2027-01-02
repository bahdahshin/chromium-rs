// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the part of `media/midi/midi_service.h` and `.cc` that the MIDI
//! manager needs: the service that owns the manager of a platform, creates it
//! on the first session, and destroys it when no session is open.
//!
//! Not ported here: the default constructor and `ManagerFactory::Create()`,
//! which choose the platform manager, and `task_service()` and
//! `GetTaskRunner()`, which need `task_service.cc` and the threads of the
//! platform managers. See `lib.rs`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};

use crate::midi_manager::{MidiManager, MidiManagerClient};

/// `MidiService::ManagerFactory`: creates the manager of the platform. The
/// service owns the manager it creates.
pub trait ManagerFactory {
    /// `Create()`. The manager may keep a `Weak` pointer to `service`.
    fn create(&self, service: &Rc<MidiService>) -> Rc<MidiManager>;
}

/// The service that owns one [`MidiManager`] at a time. It is shared with
/// `Rc`, because the manager keeps a `Weak` pointer to it.
pub struct MidiService {
    manager_factory: Box<dyn ManagerFactory>,
    manager: RefCell<Option<Rc<MidiManager>>>,
    histograms: Histograms,
}

impl MidiService {
    /// `MidiService(std::unique_ptr<ManagerFactory>)`.
    pub fn new(manager_factory: Box<dyn ManagerFactory>) -> Rc<Self> {
        Rc::new(Self {
            manager_factory,
            manager: RefCell::new(None),
            histograms: Histograms::default(),
        })
    }

    /// `TimestampToTimeDeltaDelay()`. `now` is the current time of the
    /// `TimeTicks` clock, which the C++ function reads itself.
    pub fn timestamp_to_time_delta_delay(timestamp: TimeTicks, now: TimeTicks) -> TimeDelta {
        if timestamp.is_null() {
            return TimeDelta::default();
        }
        let delta = timestamp - now;
        if delta < TimeDelta::default() {
            TimeDelta::default()
        } else {
            delta
        }
    }

    /// The histograms of the service and its managers.
    pub fn histograms(&self) -> Histograms {
        self.histograms.clone()
    }

    /// `Shutdown()`: ends all sessions and releases the manager.
    pub fn shutdown(&self) {
        let manager = self.manager.borrow_mut().take();
        if let Some(manager) = manager {
            manager.end_all_sessions();
        }
    }

    /// `StartSession()`. Creates the manager if there is none.
    pub fn start_session(self: &Rc<Self>, client: &Rc<dyn MidiManagerClient>) {
        let manager = {
            let mut slot = self.manager.borrow_mut();
            slot.get_or_insert_with(|| self.manager_factory.create(self))
                .clone()
        };
        manager.start_session(client);
    }

    /// `EndSession()`. Returns false if `client` had no session. The manager
    /// is released when no session is open any more.
    pub fn end_session(&self, client: &Rc<dyn MidiManagerClient>) -> bool {
        let manager = self.manager.borrow().clone();
        let Some(manager) = manager else {
            return false;
        };
        if !manager.end_session(client) {
            return false;
        }
        if !manager.has_open_session() {
            *self.manager.borrow_mut() = None;
        }
        true
    }

    /// `DispatchSendMidiData()`. Does nothing if no manager exists, because a
    /// renderer can send data without an open session.
    pub fn dispatch_send_midi_data(
        &self,
        client: &Rc<dyn MidiManagerClient>,
        port_index: u32,
        data: &[u8],
        timestamp: TimeTicks,
    ) {
        let manager = self.manager.borrow().clone();
        if let Some(manager) = manager {
            manager.dispatch_send_midi_data(client, port_index, data, timestamp);
        }
    }
}

impl Drop for MidiService {
    /// `~MidiService()`: the manager must be released by `shutdown` first.
    fn drop(&mut self) {
        debug_assert!(self.manager.get_mut().is_none());
    }
}
