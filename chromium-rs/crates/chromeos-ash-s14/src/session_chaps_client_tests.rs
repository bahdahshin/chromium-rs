// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `session_chaps_client.rs`, ported from
//! `session_chaps_client_unittest.cc`. They use `FakeChapsClient`, the port of
//! `chromeos/ash/components/dbus/chaps/fake_chaps_client.cc`.

use super::*;
use crate::chaps_client::{
    ArrayOfUint64Callback, DataCallback, GenerateKeyPairCallback, GetAttributeValueCallback,
    ResultCodeCallback, Uint64Callback,
};
use crate::pkcs11_definitions::{CKR_GENERAL_ERROR, CKR_OK, CKR_SESSION_CLOSED};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

/// `FakeChapsClient`, the port of `fake_chaps_client.cc`. Each reply is queued
/// as a task, as the C++ posts it to the task runner, and the test runs the queue
/// with `run_until_idle`. The fake keeps the same state and gives the same results
/// as the C++ fake.
struct FakeChapsClient {
    state: RefCell<FakeState>,
    pending: RefCell<VecDeque<Box<dyn FnOnce()>>>,
}

struct FakeState {
    next_session_id: u64,
    open_sessions: BTreeMap<u64, u64>,
    next_object_id: u64,
    /// Slot id to object id to the stored attributes.
    stored_objects: BTreeMap<u64, BTreeMap<u64, Vec<u8>>>,
    find_objects_init_called: BTreeMap<u64, bool>,
    sign_init_called: BTreeMap<u64, bool>,
    simulated_open_session_result_code: Option<u32>,
    open_session_call_counter: usize,
}

impl FakeChapsClient {
    fn new() -> Self {
        Self {
            state: RefCell::new(FakeState {
                next_session_id: 1,
                open_sessions: BTreeMap::new(),
                next_object_id: 1,
                stored_objects: BTreeMap::new(),
                find_objects_init_called: BTreeMap::new(),
                sign_init_called: BTreeMap::new(),
                simulated_open_session_result_code: None,
                open_session_call_counter: 0,
            }),
            pending: RefCell::new(VecDeque::new()),
        }
    }

    fn post(&self, task: Box<dyn FnOnce()>) {
        self.pending.borrow_mut().push_back(task);
    }

    /// Runs the posted replies until there are none left. No borrow is held while
    /// a reply runs, because a reply may call the client again.
    fn run_until_idle(&self) {
        loop {
            let task = self.pending.borrow_mut().pop_front();
            match task {
                Some(task) => task(),
                None => break,
            }
        }
    }

    fn simulate_open_session_error(&self, result_code: u32) {
        self.state.borrow_mut().simulated_open_session_result_code = Some(result_code);
    }

    fn get_and_reset_open_session_counter(&self) -> usize {
        std::mem::take(&mut self.state.borrow_mut().open_session_call_counter)
    }

    /// `FindObject`: the slot of the object, or the error code.
    fn find_object(state: &FakeState, session_id: u64, object_handle: u64) -> Result<u64, u32> {
        let slot_id = *state
            .open_sessions
            .get(&session_id)
            .ok_or(CKR_SESSION_CLOSED)?;
        let exists = state
            .stored_objects
            .get(&slot_id)
            .is_some_and(|objects| objects.contains_key(&object_handle));
        if exists {
            Ok(slot_id)
        } else {
            Err(CKR_GENERAL_ERROR)
        }
    }
}

impl ChapsClient for FakeChapsClient {
    fn get_mechanism_list(&self, _slot_id: u64, callback: ArrayOfUint64Callback) {
        self.post(Box::new(move || callback(Vec::new(), CKR_GENERAL_ERROR)));
    }

    fn open_session(&self, slot_id: u64, _flags: u64, callback: Uint64Callback) {
        let reply = {
            let mut state = self.state.borrow_mut();
            state.open_session_call_counter += 1;
            match state.simulated_open_session_result_code {
                Some(result_code) => (0, result_code),
                None => {
                    let session_id = state.next_session_id;
                    state.next_session_id += 1;
                    state.open_sessions.insert(session_id, slot_id);
                    (session_id, CKR_OK)
                }
            }
        };
        self.post(Box::new(move || callback(reply.0, reply.1)));
    }

    fn create_object(&self, session_id: u64, attributes: &[u8], callback: Uint64Callback) {
        let reply = {
            let mut state = self.state.borrow_mut();
            match state.open_sessions.get(&session_id).copied() {
                None => (0, CKR_SESSION_CLOSED),
                Some(slot_id) => {
                    let object_id = state.next_object_id;
                    state.next_object_id += 1;
                    state
                        .stored_objects
                        .entry(slot_id)
                        .or_default()
                        .insert(object_id, attributes.to_vec());
                    (object_id, CKR_OK)
                }
            }
        };
        self.post(Box::new(move || callback(reply.0, reply.1)));
    }

    fn destroy_object(&self, session_id: u64, object_handle: u64, callback: ResultCodeCallback) {
        let result_code = {
            let mut state = self.state.borrow_mut();
            match Self::find_object(&state, session_id, object_handle) {
                Err(code) => code,
                Ok(slot_id) => {
                    if let Some(objects) = state.stored_objects.get_mut(&slot_id) {
                        objects.remove(&object_handle);
                    }
                    CKR_OK
                }
            }
        };
        self.post(Box::new(move || callback(result_code)));
    }

    fn get_attribute_value(
        &self,
        session_id: u64,
        object_handle: u64,
        _attributes_query: &[u8],
        callback: GetAttributeValueCallback,
    ) {
        // The fake returns all stored attributes, whatever the query is.
        let reply = {
            let state = self.state.borrow();
            match Self::find_object(&state, session_id, object_handle) {
                Err(code) => (Vec::new(), code),
                Ok(slot_id) => {
                    let attrs = state.stored_objects[&slot_id][&object_handle].clone();
                    (attrs, CKR_OK)
                }
            }
        };
        self.post(Box::new(move || callback(reply.0, reply.1)));
    }

    fn set_attribute_value(
        &self,
        session_id: u64,
        object_handle: u64,
        attributes: &[u8],
        callback: ResultCodeCallback,
    ) {
        let result_code = {
            let mut state = self.state.borrow_mut();
            match Self::find_object(&state, session_id, object_handle) {
                Err(code) => code,
                Ok(slot_id) => {
                    state
                        .stored_objects
                        .entry(slot_id)
                        .or_default()
                        .insert(object_handle, attributes.to_vec());
                    CKR_OK
                }
            }
        };
        self.post(Box::new(move || callback(result_code)));
    }

    fn find_objects_init(&self, session_id: u64, _attributes: &[u8], callback: ResultCodeCallback) {
        let result_code = {
            let mut state = self.state.borrow_mut();
            if !state.open_sessions.contains_key(&session_id) {
                CKR_SESSION_CLOSED
            } else if state
                .find_objects_init_called
                .get(&session_id)
                .copied()
                .unwrap_or(false)
            {
                // Another search is already in progress for this session.
                CKR_GENERAL_ERROR
            } else {
                state.find_objects_init_called.insert(session_id, true);
                CKR_OK
            }
        };
        self.post(Box::new(move || callback(result_code)));
    }

    fn find_objects(
        &self,
        session_id: u64,
        _max_object_count: u64,
        callback: ArrayOfUint64Callback,
    ) {
        let reply = {
            let state = self.state.borrow();
            if !state
                .find_objects_init_called
                .get(&session_id)
                .copied()
                .unwrap_or(false)
            {
                (Vec::new(), CKR_GENERAL_ERROR)
            } else {
                match state.open_sessions.get(&session_id) {
                    None => (Vec::new(), CKR_SESSION_CLOSED),
                    Some(slot_id) => {
                        let found: Vec<u64> = state
                            .stored_objects
                            .get(slot_id)
                            .map(|objects| objects.keys().copied().collect())
                            .unwrap_or_default();
                        (found, CKR_OK)
                    }
                }
            }
        };
        self.post(Box::new(move || callback(reply.0, reply.1)));
    }

    fn find_objects_final(&self, session_id: u64, callback: ResultCodeCallback) {
        let result_code = {
            let mut state = self.state.borrow_mut();
            if !state
                .find_objects_init_called
                .get(&session_id)
                .copied()
                .unwrap_or(false)
            {
                CKR_GENERAL_ERROR
            } else {
                state.find_objects_init_called.insert(session_id, false);
                CKR_OK
            }
        };
        self.post(Box::new(move || callback(result_code)));
    }

    fn sign_init(
        &self,
        session_id: u64,
        _mechanism_type: u64,
        _mechanism_parameter: &[u8],
        key_handle: u64,
        callback: ResultCodeCallback,
    ) {
        let result_code = {
            let mut state = self.state.borrow_mut();
            match Self::find_object(&state, session_id, key_handle) {
                Err(code) => code,
                Ok(_) => {
                    if state
                        .sign_init_called
                        .get(&session_id)
                        .copied()
                        .unwrap_or(false)
                    {
                        // Another signing is already in progress for this session.
                        CKR_GENERAL_ERROR
                    } else {
                        state.sign_init_called.insert(session_id, true);
                        CKR_OK
                    }
                }
            }
        };
        self.post(Box::new(move || callback(result_code)));
    }

    fn sign(&self, session_id: u64, data: &[u8], _max_out_length: u64, callback: DataCallback) {
        let reply = {
            let state = self.state.borrow();
            if state
                .sign_init_called
                .get(&session_id)
                .copied()
                .unwrap_or(false)
            {
                // The fake returns the data as the signature.
                (data.len() as u64, data.to_vec(), CKR_OK)
            } else {
                (0, Vec::new(), CKR_GENERAL_ERROR)
            }
        };
        self.post(Box::new(move || callback(reply.0, reply.1, reply.2)));
    }

    fn generate_key_pair(
        &self,
        session_id: u64,
        _mechanism_type: u64,
        _mechanism_parameter: &[u8],
        public_attributes: &[u8],
        private_attributes: &[u8],
        callback: GenerateKeyPairCallback,
    ) {
        let reply = {
            let mut state = self.state.borrow_mut();
            match state.open_sessions.get(&session_id).copied() {
                None => (0, 0, CKR_SESSION_CLOSED),
                Some(slot_id) => {
                    let public_id = state.next_object_id;
                    state.next_object_id += 1;
                    let private_id = state.next_object_id;
                    state.next_object_id += 1;
                    let objects = state.stored_objects.entry(slot_id).or_default();
                    objects.insert(public_id, public_attributes.to_vec());
                    objects.insert(private_id, private_attributes.to_vec());
                    (public_id, private_id, CKR_OK)
                }
            }
        };
        self.post(Box::new(move || callback(reply.0, reply.1, reply.2)));
    }
}

/// A slot that a callback fills, read by the test after the callback ran.
type Output<T> = Rc<RefCell<Option<T>>>;
/// A callback of two arguments that writes them to an `Output`.
type Callback2<A, B> = Box<dyn FnOnce(A, B)>;
/// The output of a callback of three arguments.
type Output3<A, B, C> = Rc<RefCell<Option<(A, B, C)>>>;
/// A callback of three arguments that writes them to an `Output3`.
type Callback3<A, B, C> = Box<dyn FnOnce(A, B, C)>;

fn capture1<A: 'static>() -> (Output<A>, Box<dyn FnOnce(A)>) {
    let out: Output<A> = Rc::new(RefCell::new(None));
    let writer = out.clone();
    (out, Box::new(move |a| *writer.borrow_mut() = Some(a)))
}

fn capture2<A: 'static, B: 'static>() -> (Output<(A, B)>, Callback2<A, B>) {
    let out: Output<(A, B)> = Rc::new(RefCell::new(None));
    let writer = out.clone();
    (
        out,
        Box::new(move |a, b| *writer.borrow_mut() = Some((a, b))),
    )
}

fn capture3<A: 'static, B: 'static, C: 'static>() -> (Output3<A, B, C>, Callback3<A, B, C>) {
    let out: Output3<A, B, C> = Rc::new(RefCell::new(None));
    let writer = out.clone();
    (
        out,
        Box::new(move |a, b, c| *writer.borrow_mut() = Some((a, b, c))),
    )
}

/// `TestFuture::Get`: the value that the callback gave. Panics if it did not run.
fn take<T>(out: &Output<T>) -> T {
    out.borrow_mut().take().expect("the callback ran")
}

struct Fixture {
    fake: Rc<FakeChapsClient>,
    client: SessionChapsClientImpl<FakeChapsClient>,
}

fn fixture() -> Fixture {
    let fake = Rc::new(FakeChapsClient::new());
    let client = SessionChapsClientImpl::new(Some(fake.clone()));
    Fixture { fake, client }
}

const FAKE_ATTRS: [u8; 3] = [1, 1, 1];
const FAKE_QUERY: [u8; 3] = [2, 2, 2];

fn create_object(f: &Fixture, slot_id: SlotId, attributes: &[u8]) -> ObjectHandle {
    let (out, cb) = capture2::<ObjectHandle, u32>();
    f.client.create_object(slot_id, attributes, 1, cb);
    f.fake.run_until_idle();
    let (handle, result_code) = take(&out);
    assert_eq!(result_code, CKR_OK);
    handle
}

fn get_attribute_value(f: &Fixture, slot_id: SlotId, handle: ObjectHandle) -> (Vec<u8>, u32) {
    let (out, cb) = capture2::<Vec<u8>, u32>();
    f.client
        .get_attribute_value(slot_id, handle, FAKE_QUERY.to_vec(), 1, cb);
    f.fake.run_until_idle();
    take(&out)
}

#[test]
fn create_and_fetch_object() {
    let f = fixture();
    let (out, cb) = capture2::<ObjectHandle, u32>();
    f.client.create_object(SlotId::new(1), &FAKE_ATTRS, 1, cb);
    f.fake.run_until_idle();
    let (handle, result_code) = take(&out);
    assert_eq!(result_code, CKR_OK);
    assert_ne!(handle, ObjectHandle::new(0));

    let (attrs, result_code) = get_attribute_value(&f, SlotId::new(1), handle);
    assert_eq!(result_code, CKR_OK);
    assert_eq!(attrs, FAKE_ATTRS.to_vec());
}

#[test]
fn create_find_destroy_object() {
    let f = fixture();
    let handle = create_object(&f, SlotId::new(1), &FAKE_ATTRS);

    let (out, cb) = capture2::<Vec<ObjectHandle>, u32>();
    f.client
        .find_objects(SlotId::new(1), FAKE_QUERY.to_vec(), 1, cb);
    f.fake.run_until_idle();
    let (found, result_code) = take(&out);
    assert_eq!(result_code, CKR_OK);
    assert_eq!(found, vec![handle]);

    let (out, cb) = capture1::<u32>();
    f.client.destroy_object(SlotId::new(1), handle, 1, cb);
    f.fake.run_until_idle();
    assert_eq!(take(&out), CKR_OK);

    let (out, cb) = capture2::<Vec<ObjectHandle>, u32>();
    f.client
        .find_objects(SlotId::new(1), FAKE_QUERY.to_vec(), 1, cb);
    f.fake.run_until_idle();
    let (found, result_code) = take(&out);
    assert_eq!(result_code, CKR_OK);
    assert_eq!(found, Vec::<ObjectHandle>::new());
}

/// `GetAttributeValue` returns what `SetAttributeValue` wrote.
#[test]
fn set_get_attribute_value() {
    let f = fixture();
    let handle = create_object(&f, SlotId::new(1), &FAKE_ATTRS);
    let attrs2 = vec![9, 9, 9, 9];
    assert_ne!(FAKE_ATTRS.to_vec(), attrs2);

    let (out, cb) = capture1::<u32>();
    f.client
        .set_attribute_value(SlotId::new(1), handle, attrs2.clone(), 1, cb);
    f.fake.run_until_idle();
    assert_eq!(take(&out), CKR_OK);

    let (attrs, result_code) = get_attribute_value(&f, SlotId::new(1), handle);
    assert_eq!(result_code, CKR_OK);
    assert_eq!(attrs, attrs2);
}

#[test]
fn sign() {
    const MECHANISM_TYPE: u64 = 11;
    let mechanism_params = vec![2, 2, 2];
    let data = vec![4, 4, 4];
    // The fake returns the data as the signature.
    let expected_signature = data.clone();

    let f = fixture();
    let handle = create_object(&f, SlotId::new(1), &FAKE_ATTRS);

    let (out, cb) = capture2::<Vec<u8>, u32>();
    f.client.sign(
        SlotId::new(1),
        Mechanism {
            mechanism_type: MECHANISM_TYPE,
            parameter: mechanism_params,
        },
        handle,
        data,
        1,
        cb,
    );
    f.fake.run_until_idle();
    let (signature, result_code) = take(&out);
    assert_eq!(signature, expected_signature);
    assert_eq!(result_code, CKR_OK);
}

#[test]
fn generate_and_get_key_pair() {
    const MECHANISM_TYPE: u64 = 11;
    let mechanism_params = vec![2, 2, 2];
    let public_attrs = vec![3, 3, 3];
    let private_attrs = vec![4, 4, 4];

    let f = fixture();
    let (out, cb) = capture3::<ObjectHandle, ObjectHandle, u32>();
    f.client.generate_key_pair(
        SlotId::new(1),
        Mechanism {
            mechanism_type: MECHANISM_TYPE,
            parameter: mechanism_params,
        },
        public_attrs.clone(),
        private_attrs.clone(),
        1,
        cb,
    );
    f.fake.run_until_idle();
    let (pub_handle, priv_handle, result_code) = take(&out);
    assert_eq!(result_code, CKR_OK);
    assert_ne!(pub_handle, ObjectHandle::new(0));
    assert_ne!(priv_handle, ObjectHandle::new(0));
    assert_ne!(pub_handle, priv_handle);

    let (attrs, result_code) = get_attribute_value(&f, SlotId::new(1), pub_handle);
    assert_eq!(result_code, CKR_OK);
    assert_eq!(attrs, public_attrs);

    let (attrs, result_code) = get_attribute_value(&f, SlotId::new(1), priv_handle);
    assert_eq!(result_code, CKR_OK);
    assert_eq!(attrs, private_attrs);
}

/// When the session cannot be opened, every method fails.
#[test]
fn cannot_open_session_then_all_methods_fail() {
    let f = fixture();
    f.fake.simulate_open_session_error(CKR_GENERAL_ERROR);
    // `get_mechanism_list` does not need a session, so the test does not call it.

    let (out, cb) = capture2::<ObjectHandle, u32>();
    f.client.create_object(SlotId::new(1), &[], 1, cb);
    f.fake.run_until_idle();
    assert_ne!(take(&out).1, CKR_OK);

    let (out, cb) = capture1::<u32>();
    f.client
        .destroy_object(SlotId::new(1), ObjectHandle::new(0), 1, cb);
    f.fake.run_until_idle();
    assert_ne!(take(&out), CKR_OK);

    let (out, cb) = capture2::<Vec<u8>, u32>();
    f.client
        .get_attribute_value(SlotId::new(1), ObjectHandle::new(1), Vec::new(), 1, cb);
    f.fake.run_until_idle();
    assert_ne!(take(&out).1, CKR_OK);

    let (out, cb) = capture1::<u32>();
    f.client
        .set_attribute_value(SlotId::new(1), ObjectHandle::new(1), Vec::new(), 1, cb);
    f.fake.run_until_idle();
    assert_ne!(take(&out), CKR_OK);

    let (out, cb) = capture2::<Vec<ObjectHandle>, u32>();
    f.client.find_objects(SlotId::new(1), Vec::new(), 1, cb);
    f.fake.run_until_idle();
    assert_ne!(take(&out).1, CKR_OK);

    let (out, cb) = capture2::<Vec<u8>, u32>();
    f.client.sign(
        SlotId::new(1),
        Mechanism {
            mechanism_type: 0,
            parameter: Vec::new(),
        },
        ObjectHandle::new(0),
        Vec::new(),
        1,
        cb,
    );
    f.fake.run_until_idle();
    assert_ne!(take(&out).1, CKR_OK);

    let (out, cb) = capture3::<ObjectHandle, ObjectHandle, u32>();
    f.client.generate_key_pair(
        SlotId::new(1),
        Mechanism {
            mechanism_type: 0,
            parameter: Vec::new(),
        },
        Vec::new(),
        Vec::new(),
        1,
        cb,
    );
    f.fake.run_until_idle();
    assert_ne!(take(&out).2, CKR_OK);
}

/// The first call to each slot opens a session. The other methods then reuse it,
/// even if new sessions cannot be opened.
#[test]
fn all_methods_dont_reopen_session() {
    let f = fixture();
    let mut objects_handles = Vec::new();
    for slot in 0..2u64 {
        objects_handles.push(create_object(&f, SlotId::new(slot), &[]));
    }

    f.fake.simulate_open_session_error(CKR_GENERAL_ERROR);

    for slot in 0..2u64 {
        create_object(&f, SlotId::new(slot), &[]);
    }

    for slot in 0..2u64 {
        let (_, result_code) =
            get_attribute_value(&f, SlotId::new(slot), objects_handles[slot as usize]);
        assert_eq!(result_code, CKR_OK);
    }

    for slot in 0..2u64 {
        let (out, cb) = capture1::<u32>();
        f.client.set_attribute_value(
            SlotId::new(slot),
            objects_handles[slot as usize],
            Vec::new(),
            1,
            cb,
        );
        f.fake.run_until_idle();
        assert_eq!(take(&out), CKR_OK);
    }

    for slot in 0..2u64 {
        let (out, cb) = capture2::<Vec<ObjectHandle>, u32>();
        f.client.find_objects(SlotId::new(slot), Vec::new(), 1, cb);
        f.fake.run_until_idle();
        assert_eq!(take(&out).1, CKR_OK);
    }

    for slot in 0..2u64 {
        let (out, cb) = capture2::<Vec<u8>, u32>();
        f.client.sign(
            SlotId::new(slot),
            Mechanism {
                mechanism_type: 0,
                parameter: Vec::new(),
            },
            objects_handles[slot as usize],
            Vec::new(),
            1,
            cb,
        );
        f.fake.run_until_idle();
        assert_eq!(take(&out).1, CKR_OK);
    }

    for slot in 0..2u64 {
        let (out, cb) = capture3::<ObjectHandle, ObjectHandle, u32>();
        f.client.generate_key_pair(
            SlotId::new(slot),
            Mechanism {
                mechanism_type: 0,
                parameter: Vec::new(),
            },
            Vec::new(),
            Vec::new(),
            1,
            cb,
        );
        f.fake.run_until_idle();
        assert_eq!(take(&out).2, CKR_OK);
    }

    for slot in 0..2u64 {
        let (out, cb) = capture1::<u32>();
        f.client
            .destroy_object(SlotId::new(slot), objects_handles[slot as usize], 1, cb);
        f.fake.run_until_idle();
        assert_eq!(take(&out), CKR_OK);
    }
}

/// When there is no open session, each method tries to open one `attempts_left`
/// times.
#[test]
fn all_methods_try_reopen_session() {
    const ATTEMPTS: i32 = 5;
    let f = fixture();
    f.fake.simulate_open_session_error(CKR_GENERAL_ERROR);
    assert_eq!(f.fake.get_and_reset_open_session_counter(), 0);

    let (out, cb) = capture2::<ObjectHandle, u32>();
    f.client.create_object(SlotId::new(1), &[], ATTEMPTS, cb);
    f.fake.run_until_idle();
    assert!(out.borrow().is_some());
    assert_eq!(
        f.fake.get_and_reset_open_session_counter(),
        ATTEMPTS as usize
    );

    let (out, cb) = capture1::<u32>();
    f.client
        .destroy_object(SlotId::new(1), ObjectHandle::new(1), ATTEMPTS, cb);
    f.fake.run_until_idle();
    assert!(out.borrow().is_some());
    assert_eq!(
        f.fake.get_and_reset_open_session_counter(),
        ATTEMPTS as usize
    );

    let (out, cb) = capture2::<Vec<u8>, u32>();
    f.client.get_attribute_value(
        SlotId::new(1),
        ObjectHandle::new(1),
        Vec::new(),
        ATTEMPTS,
        cb,
    );
    f.fake.run_until_idle();
    assert!(out.borrow().is_some());
    assert_eq!(
        f.fake.get_and_reset_open_session_counter(),
        ATTEMPTS as usize
    );

    let (out, cb) = capture1::<u32>();
    f.client.set_attribute_value(
        SlotId::new(1),
        ObjectHandle::new(1),
        Vec::new(),
        ATTEMPTS,
        cb,
    );
    f.fake.run_until_idle();
    assert!(out.borrow().is_some());
    assert_eq!(
        f.fake.get_and_reset_open_session_counter(),
        ATTEMPTS as usize
    );

    let (out, cb) = capture2::<Vec<ObjectHandle>, u32>();
    f.client
        .find_objects(SlotId::new(1), Vec::new(), ATTEMPTS, cb);
    f.fake.run_until_idle();
    assert!(out.borrow().is_some());
    assert_eq!(
        f.fake.get_and_reset_open_session_counter(),
        ATTEMPTS as usize
    );

    let (out, cb) = capture2::<Vec<u8>, u32>();
    f.client.sign(
        SlotId::new(1),
        Mechanism {
            mechanism_type: 0,
            parameter: Vec::new(),
        },
        ObjectHandle::new(0),
        Vec::new(),
        ATTEMPTS,
        cb,
    );
    f.fake.run_until_idle();
    assert!(out.borrow().is_some());
    assert_eq!(
        f.fake.get_and_reset_open_session_counter(),
        ATTEMPTS as usize
    );

    let (out, cb) = capture3::<ObjectHandle, ObjectHandle, u32>();
    f.client.generate_key_pair(
        SlotId::new(1),
        Mechanism {
            mechanism_type: 0,
            parameter: Vec::new(),
        },
        Vec::new(),
        Vec::new(),
        ATTEMPTS,
        cb,
    );
    f.fake.run_until_idle();
    assert!(out.borrow().is_some());
    assert_eq!(
        f.fake.get_and_reset_open_session_counter(),
        ATTEMPTS as usize
    );
}
