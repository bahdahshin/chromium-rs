// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/note_taking_client.h` and `.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::singleton;

/// `ash::NoteTakingClient`.
pub trait NoteTakingClient {
    /// Returns true when it can create notes.
    fn can_create_note(&self) -> bool;

    /// Called when the controller needs to create a new note.
    fn create_note(&self);
}

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn NoteTakingClient>>> = const { RefCell::new(None) };
}

/// `NoteTakingClient::GetInstance()`: the global client, or `None`.
pub fn get_instance() -> Option<Rc<dyn NoteTakingClient>> {
    singleton::get(&INSTANCE)
}

/// `NoteTakingClient::NoteTakingClient()`: makes `client` the global one.
pub fn set_instance(client: &Rc<dyn NoteTakingClient>) {
    let registered = singleton::register(&INSTANCE, client);
    debug_assert!(registered, "NoteTakingClient: an instance exists");
}
