// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/components/quick_answers/public/cpp/service/spell_check_service.h`
//! and `.cc`: the service that makes spell check dictionaries on request.
//!
//! The C++ `mojo::Receiver` is a member, bound to `this`. Here the receiver
//! is a field of [`SpellCheckService`], and it passes the calls to a separate
//! target, [`SpellCheckServiceImpl`]. The target holds no reference to the
//! receiver, so nothing is owned in a cycle.
//!
//! Each dictionary is kept alive by `mojo::MakeSelfOwnedReceiver`: the
//! receiver is released when the remote end is closed. As in the
//! `handwriting_recognizer_impl_cros` port, the self-owned receivers are kept
//! in a `thread_local!` map.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Receiver};
use chromium_mojom::chromeos::components::quick_answers::public::mojom::spell_check::{
    SpellCheckDictionary as SpellCheckDictionaryMojom, SpellCheckService as SpellCheckServiceMojom,
};
use chromium_mojom::mojo::public::mojom::base::file::ReadOnlyFile;

use super::spell_check_dictionary::{HunspellBackend, SpellCheckDictionary};

thread_local! {
    /// The dictionaries that `MakeSelfOwnedReceiver` keeps alive.
    static SELF_OWNED: RefCell<SelfOwnedReceivers> = RefCell::new(SelfOwnedReceivers::default());
}

#[derive(Default)]
struct SelfOwnedReceivers {
    next_id: u64,
    receivers: BTreeMap<u64, Receiver<dyn SpellCheckDictionaryMojom>>,
}

/// `mojo::MakeSelfOwnedReceiver(dictionary, pending_receiver)`: the receiver
/// passes the calls to `target`, and is released when the remote end is
/// closed.
fn make_self_owned_receiver(
    receiver: PendingReceiver<dyn SpellCheckDictionaryMojom>,
    target: Rc<dyn SpellCheckDictionaryMojom>,
) {
    let id = SELF_OWNED.with(|owned| {
        let mut owned = owned.borrow_mut();
        let id = owned.next_id;
        owned.next_id += 1;
        id
    });
    let bound = receiver.bind(target);
    bound.set_disconnect_handler(move || {
        // Take the receiver out before it is dropped, so that no borrow is held.
        let removed = SELF_OWNED.with(|owned| owned.borrow_mut().receivers.remove(&id));
        drop(removed);
    });
    SELF_OWNED.with(|owned| {
        owned.borrow_mut().receivers.insert(id, bound);
    });
}

/// The implementation of the mojom `SpellCheckService` calls. It makes the
/// dictionaries and holds the task queue that their pipes use.
pub struct SpellCheckServiceImpl {
    queue: TaskQueue,
    backend: Rc<dyn HunspellBackend>,
}

impl SpellCheckServiceMojom for SpellCheckServiceImpl {
    /// `CreateDictionary(file, callback)`: replies with a remote to a new
    /// dictionary, or with no remote if the file is not a valid dictionary.
    fn create_dictionary(
        &self,
        dictionary_file: ReadOnlyFile,
        callback: Box<dyn FnOnce(Option<PendingRemote<dyn SpellCheckDictionaryMojom>>)>,
    ) {
        let mut dictionary = SpellCheckDictionary::new(self.backend.clone());
        if !dictionary.initialize(dictionary_file) {
            callback(None);
            return;
        }
        let (pending_remote, pending_receiver) = bindings::pipe(&self.queue);
        make_self_owned_receiver(pending_receiver, Rc::new(dictionary));
        callback(Some(pending_remote));
    }
}

/// `quick_answers::SpellCheckService`: the receiver of the service. It is
/// bound when the service is made, and it is released with the service.
pub struct SpellCheckService {
    receiver: Receiver<dyn SpellCheckServiceMojom>,
}

impl SpellCheckService {
    /// `SpellCheckService(pending_receiver)`: binds the receiver to a new
    /// implementation that uses `backend` and `queue`.
    pub fn new(
        pending_receiver: PendingReceiver<dyn SpellCheckServiceMojom>,
        queue: TaskQueue,
        backend: Rc<dyn HunspellBackend>,
    ) -> Self {
        let target: Rc<dyn SpellCheckServiceMojom> =
            Rc::new(SpellCheckServiceImpl { queue, backend });
        Self {
            receiver: pending_receiver.bind(target),
        }
    }

    /// `receiver_.set_disconnect_handler(handler)`: runs `handler` when the
    /// remote end of the service is closed.
    pub fn set_disconnect_handler(&self, handler: impl FnOnce() + 'static) {
        self.receiver.set_disconnect_handler(handler);
    }
}

#[cfg(test)]
mod tests;
