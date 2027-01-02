// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the spell check service. The C++ directory has no unit test of its
//! own, so these check the port with a fake Hunspell backend.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingRemote};
use chromium_mojom::chromeos::components::quick_answers::public::mojom::spell_check::{
    SpellCheckDictionary as SpellCheckDictionaryMojom, SpellCheckService as SpellCheckServiceMojom,
};
use chromium_mojom::mojo::public::mojom::base::file::ReadOnlyFile;

use super::*;
use crate::spell_check_dictionary::Hunspell;

struct AnyWordHunspell;

impl Hunspell for AnyWordHunspell {
    fn spell(&self, word: &str) -> i32 {
        i32::from(word == "ok")
    }
}

/// Accepts a file whose fd is 1, and maps only that one.
struct FakeBackend;

impl HunspellBackend for FakeBackend {
    fn map_file(&self, file: ReadOnlyFile) -> Option<Vec<u8>> {
        (file.fd.0 == 1).then(|| b"ok\n".to_vec())
    }

    fn verify(&self, _dictionary: &[u8]) -> bool {
        true
    }

    fn new_hunspell(&self, _dictionary: &[u8]) -> Box<dyn Hunspell> {
        Box::new(AnyWordHunspell)
    }
}

fn file(fd: u64) -> ReadOnlyFile {
    ReadOnlyFile {
        fd: bindings::Handle(fd),
        r#async: false,
    }
}

/// Makes the service, and returns the remote to it and the queue.
fn make_service() -> (
    SpellCheckService,
    bindings::Remote<dyn SpellCheckServiceMojom>,
    TaskQueue,
) {
    let queue = TaskQueue::default();
    let (pending_remote, pending_receiver) = bindings::pipe(&queue);
    let service = SpellCheckService::new(pending_receiver, queue.clone(), Rc::new(FakeBackend));
    (service, pending_remote.bind(), queue)
}

/// The reply of `create_dictionary`, once it has been made.
type DictionaryReply = Option<Option<PendingRemote<dyn SpellCheckDictionaryMojom>>>;

#[test]
fn create_dictionary_replies_with_a_remote_to_a_valid_dictionary() {
    let (_service, remote, queue) = make_service();
    let reply: Rc<RefCell<DictionaryReply>> = Rc::new(RefCell::new(None));
    let sink = reply.clone();
    remote.call(move |service| {
        service.create_dictionary(
            file(1),
            Box::new(move |dictionary| *sink.borrow_mut() = Some(dictionary)),
        );
    });
    queue.run_until_idle();

    let dictionary = reply.borrow_mut().take().expect("the service replies");
    let dictionary = dictionary.expect("a dictionary is made");
    let dictionary_remote = dictionary.bind();

    let answer = Rc::new(Cell::new(None));
    let sink = answer.clone();
    dictionary_remote.call(move |dictionary| {
        dictionary.check_spelling(
            "ok".to_owned(),
            Box::new(move |correct| sink.set(Some(correct))),
        );
    });
    queue.run_until_idle();
    assert_eq!(answer.get(), Some(true));
}

#[test]
fn create_dictionary_replies_with_no_remote_for_an_invalid_file() {
    let (_service, remote, queue) = make_service();
    let reply: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));
    let sink = reply.clone();
    remote.call(move |service| {
        service.create_dictionary(
            file(2),
            Box::new(move |dictionary| *sink.borrow_mut() = Some(dictionary.is_none())),
        );
    });
    queue.run_until_idle();
    assert_eq!(*reply.borrow(), Some(true));
}
