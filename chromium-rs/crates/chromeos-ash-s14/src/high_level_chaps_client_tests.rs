// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `high_level_chaps_client.rs`, ported from
//! `high_level_chaps_client_unittest.cc`. They use `MockSession`, a
//! `SessionChapsClient` that records the calls and keeps each callback until the
//! test runs it, as the C++ test mock does with `MoveArg` and `RunOnceCallback`.

use super::*;
use crate::chaps_proto::AttributeList;
use crate::pkcs11_definitions::{
    CKA_MODULUS, CKR_BUFFER_TOO_SMALL, CKR_GENERAL_ERROR, CKR_OK, CK_UNAVAILABLE_INFORMATION,
};
use crate::session_chaps_client::{
    FindObjectsCallback, GetMechanismListCallback, Mechanism, SessionGenerateKeyPairCallback,
    SessionGetAttributeValueCallback, SetAttributeValueCallback, SignCallback,
};
use std::cell::RefCell;
use std::collections::VecDeque;

/// A call that the mock received.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Call {
    GetMechanismList {
        slot: SlotId,
    },
    CreateObject {
        slot: SlotId,
        attributes: Vec<u8>,
    },
    DestroyObject {
        slot: SlotId,
        handle: ObjectHandle,
    },
    GetAttributeValue {
        slot: SlotId,
        handle: ObjectHandle,
        query: Vec<u8>,
    },
    SetAttributeValue {
        slot: SlotId,
        handle: ObjectHandle,
        attributes: Vec<u8>,
    },
    FindObjects {
        slot: SlotId,
        attributes: Vec<u8>,
    },
    Sign {
        slot: SlotId,
        mechanism: u64,
        parameter: Vec<u8>,
        key: ObjectHandle,
        data: Vec<u8>,
    },
    GenerateKeyPair {
        slot: SlotId,
        mechanism: u64,
        parameter: Vec<u8>,
        public: Vec<u8>,
        private: Vec<u8>,
    },
}

/// A callback that the test has not run yet.
enum Pending {
    CreateObject(CreateObjectCallback),
    DestroyObject(DestroyObjectCallback),
    GetAttributeValue(SessionGetAttributeValueCallback),
    SetAttributeValue(SetAttributeValueCallback),
    FindObjects(FindObjectsCallback),
    Sign(SignCallback),
    GenerateKeyPair(SessionGenerateKeyPairCallback),
}

#[derive(Default)]
struct MockSession {
    calls: RefCell<Vec<Call>>,
    pending: RefCell<VecDeque<Pending>>,
}

impl MockSession {
    fn record(&self, call: Call, pending: Pending) {
        self.calls.borrow_mut().push(call);
        self.pending.borrow_mut().push_back(pending);
    }

    fn last_call(&self) -> Call {
        self.calls
            .borrow()
            .last()
            .cloned()
            .expect("a call was made")
    }

    fn count_destroys(&self, handle: ObjectHandle) -> usize {
        self.calls
            .borrow()
            .iter()
            .filter(|call| matches!(call, Call::DestroyObject { handle: h, .. } if *h == handle))
            .count()
    }

    fn take(&self) -> Pending {
        self.pending
            .borrow_mut()
            .pop_front()
            .expect("a callback is pending")
    }

    fn take_create(&self) -> CreateObjectCallback {
        match self.take() {
            Pending::CreateObject(cb) => cb,
            _ => panic!("unexpected call"),
        }
    }

    fn take_destroy(&self) -> DestroyObjectCallback {
        match self.take() {
            Pending::DestroyObject(cb) => cb,
            _ => panic!("unexpected call"),
        }
    }

    fn take_get_attribute_value(&self) -> SessionGetAttributeValueCallback {
        match self.take() {
            Pending::GetAttributeValue(cb) => cb,
            _ => panic!("unexpected call"),
        }
    }

    fn take_set_attribute_value(&self) -> SetAttributeValueCallback {
        match self.take() {
            Pending::SetAttributeValue(cb) => cb,
            _ => panic!("unexpected call"),
        }
    }

    fn take_find_objects(&self) -> FindObjectsCallback {
        match self.take() {
            Pending::FindObjects(cb) => cb,
            _ => panic!("unexpected call"),
        }
    }

    fn take_sign(&self) -> SignCallback {
        match self.take() {
            Pending::Sign(cb) => cb,
            _ => panic!("unexpected call"),
        }
    }

    fn take_generate_key_pair(&self) -> SessionGenerateKeyPairCallback {
        match self.take() {
            Pending::GenerateKeyPair(cb) => cb,
            _ => panic!("unexpected call"),
        }
    }
}

impl SessionChapsClient for MockSession {
    fn get_mechanism_list(&self, slot_id: SlotId, callback: GetMechanismListCallback) {
        // The mock does not keep this callback: no test waits for it.
        self.calls
            .borrow_mut()
            .push(Call::GetMechanismList { slot: slot_id });
        callback(Vec::new(), CKR_OK);
    }

    fn create_object(
        &self,
        slot_id: SlotId,
        attributes: &[u8],
        _attempts_left: i32,
        callback: CreateObjectCallback,
    ) {
        self.record(
            Call::CreateObject {
                slot: slot_id,
                attributes: attributes.to_vec(),
            },
            Pending::CreateObject(callback),
        );
    }

    fn destroy_object(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        _attempts_left: i32,
        callback: DestroyObjectCallback,
    ) {
        self.record(
            Call::DestroyObject {
                slot: slot_id,
                handle: object_handle,
            },
            Pending::DestroyObject(callback),
        );
    }

    fn get_attribute_value(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attributes_query: Vec<u8>,
        _attempts_left: i32,
        callback: SessionGetAttributeValueCallback,
    ) {
        self.record(
            Call::GetAttributeValue {
                slot: slot_id,
                handle: object_handle,
                query: attributes_query,
            },
            Pending::GetAttributeValue(callback),
        );
    }

    fn set_attribute_value(
        &self,
        slot_id: SlotId,
        object_handle: ObjectHandle,
        attributes: Vec<u8>,
        _attempts_left: i32,
        callback: SetAttributeValueCallback,
    ) {
        self.record(
            Call::SetAttributeValue {
                slot: slot_id,
                handle: object_handle,
                attributes,
            },
            Pending::SetAttributeValue(callback),
        );
    }

    fn find_objects(
        &self,
        slot_id: SlotId,
        attributes: Vec<u8>,
        _attempts_left: i32,
        callback: FindObjectsCallback,
    ) {
        self.record(
            Call::FindObjects {
                slot: slot_id,
                attributes,
            },
            Pending::FindObjects(callback),
        );
    }

    fn sign(
        &self,
        slot_id: SlotId,
        mechanism: Mechanism,
        key_handle: ObjectHandle,
        data: Vec<u8>,
        _attempts_left: i32,
        callback: SignCallback,
    ) {
        self.record(
            Call::Sign {
                slot: slot_id,
                mechanism: mechanism.mechanism_type,
                parameter: mechanism.parameter,
                key: key_handle,
                data,
            },
            Pending::Sign(callback),
        );
    }

    fn generate_key_pair(
        &self,
        slot_id: SlotId,
        mechanism: Mechanism,
        public_key_attributes: Vec<u8>,
        private_key_attributes: Vec<u8>,
        _attempts_left: i32,
        callback: SessionGenerateKeyPairCallback,
    ) {
        self.record(
            Call::GenerateKeyPair {
                slot: slot_id,
                mechanism: mechanism.mechanism_type,
                parameter: mechanism.parameter,
                public: public_key_attributes,
                private: private_key_attributes,
            },
            Pending::GenerateKeyPair(callback),
        );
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

fn take<T>(out: &Output<T>) -> T {
    out.borrow_mut().take().expect("the callback ran")
}

fn parse(bytes: &[u8]) -> AttributeList {
    AttributeList::parse(bytes).expect("a valid serialized list")
}

/// `GetFakeAttributes`: three attributes whose types and values depend on `seed`.
fn get_fake_attributes(seed: usize) -> AttributeList {
    let seed = seed % 20;
    let mut attributes = AttributeList::default();
    for i in seed..seed + 3 {
        let attr = attributes.add_attributes();
        attr.set_type(i as u32);
        attr.set_length(i as u32);
        attr.set_value(vec![b'a'; 5 + i]);
    }
    attributes
}

/// `GetFakeAttributeSize`: the size that the fake asks for, below 128 bytes.
fn get_fake_attribute_size(attr_type: u32) -> u32 {
    attr_type % 128
}

const SLOT: SlotId = SlotId::new(1);

struct Fixture {
    mock: Rc<MockSession>,
    client: HighLevelChapsClientImpl<MockSession>,
}

fn fixture() -> Fixture {
    let mock = Rc::new(MockSession::default());
    let client = HighLevelChapsClientImpl::new(mock.clone());
    Fixture { mock, client }
}

/// Answers each pending `DestroyObject` with `result(handle)`, until none is left.
fn answer_destroys(mock: &MockSession, result: impl Fn(ObjectHandle) -> u32) {
    loop {
        let pending = mock.pending.borrow_mut().pop_front();
        let Some(pending) = pending else {
            return;
        };
        let Pending::DestroyObject(callback) = pending else {
            panic!("unexpected call");
        };
        let Call::DestroyObject { handle, .. } = mock.last_call() else {
            panic!("the last call is the destroy");
        };
        callback(result(handle));
    }
}

#[test]
fn create_object() {
    let f = fixture();
    let attributes = get_fake_attributes(0);
    let (out, callback) = capture2::<ObjectHandle, u32>();
    f.client.create_object(SLOT, &attributes, callback);

    let Call::CreateObject {
        slot,
        attributes: bytes,
    } = f.mock.last_call()
    else {
        panic!("a create call");
    };
    assert_eq!(slot, SLOT);
    assert_eq!(parse(&bytes).serialize(), attributes.serialize());

    f.mock.take_create()(ObjectHandle::new(20), 300);
    assert_eq!(take(&out), (ObjectHandle::new(20), 300));
}

#[test]
fn destroy_object() {
    let f = fixture();
    let (out, callback) = capture1::<u32>();
    f.client
        .destroy_object(SLOT, ObjectHandle::new(20), callback);

    assert_eq!(
        f.mock.last_call(),
        Call::DestroyObject {
            slot: SLOT,
            handle: ObjectHandle::new(20)
        }
    );
    f.mock.take_destroy()(300);
    assert_eq!(take(&out), 300);
}

#[test]
fn destroy_objects_with_retries_full_success() {
    let f = fixture();
    let handles = vec![
        ObjectHandle::new(20),
        ObjectHandle::new(30),
        ObjectHandle::new(40),
    ];
    let (out, callback) = capture1::<u32>();
    f.client
        .destroy_objects_with_retries(SLOT, handles.clone(), callback);

    answer_destroys(&f.mock, |_| CKR_OK);
    for handle in &handles {
        assert_eq!(f.mock.count_destroys(*handle), 1);
    }
    assert_eq!(take(&out), CKR_OK);
}

/// One object fails every time, and the others succeed. The failed object is
/// tried three times: once, and twice more as a retry.
#[test]
fn destroy_objects_with_retries_partial_success() {
    let f = fixture();
    let handles = vec![
        ObjectHandle::new(20),
        ObjectHandle::new(30),
        ObjectHandle::new(40),
    ];
    let (out, callback) = capture1::<u32>();
    f.client
        .destroy_objects_with_retries(SLOT, handles, callback);

    answer_destroys(&f.mock, |handle| {
        if handle == ObjectHandle::new(30) {
            CKR_GENERAL_ERROR
        } else {
            CKR_OK
        }
    });
    assert_eq!(f.mock.count_destroys(ObjectHandle::new(20)), 1);
    assert_eq!(f.mock.count_destroys(ObjectHandle::new(30)), 3);
    assert_eq!(f.mock.count_destroys(ObjectHandle::new(40)), 1);
    assert_eq!(take(&out), CKR_GENERAL_ERROR);
}

#[test]
fn destroy_objects_with_retries_full_failure() {
    let f = fixture();
    let handles = vec![
        ObjectHandle::new(20),
        ObjectHandle::new(30),
        ObjectHandle::new(40),
    ];
    let (out, callback) = capture1::<u32>();
    f.client
        .destroy_objects_with_retries(SLOT, handles.clone(), callback);

    answer_destroys(&f.mock, |_| CKR_GENERAL_ERROR);
    for handle in &handles {
        assert_eq!(f.mock.count_destroys(*handle), 3);
    }
    assert_eq!(take(&out), CKR_GENERAL_ERROR);
}

/// The attributes come back on the first try, because the buffers were big enough.
#[test]
fn get_attribute_value_first_try_success() {
    let f = fixture();
    let attribute_ids = vec![AttributeId::Modulus, AttributeId::PublicExponent];
    let (out, callback) = capture2::<AttributeList, u32>();
    f.client
        .get_attribute_value(SLOT, ObjectHandle::new(20), attribute_ids.clone(), callback);

    let Call::GetAttributeValue { query, .. } = f.mock.last_call() else {
        panic!("a get call");
    };
    let mut requested = parse(&query);
    let mut requested_types = Vec::new();
    for i in 0..requested.attributes_size() {
        let attr = requested.mutable_attributes(i).expect("in range");
        requested_types.push(attr.attr_type());
        // The caller sets the length, and a buffer for the value.
        assert!(attr.length() > 0);
        assert!(attr.has_value());
        let value = vec![b'a'; 5 + i];
        attr.set_length(value.len() as u32);
        attr.set_value(value);
    }
    let mut expected: Vec<u32> = attribute_ids.iter().map(|id| *id as u32).collect();
    expected.sort_unstable();
    requested_types.sort_unstable();
    assert_eq!(requested_types, expected);

    let reply = requested.serialize();
    f.mock.take_get_attribute_value()(reply, CKR_OK);
    let (attributes, result_code) = take(&out);
    assert_eq!(result_code, CKR_OK);
    assert_eq!(attributes.serialize(), requested.serialize());
}

/// The buffers are too small, so the client asks for the sizes, and then asks for
/// the values with those sizes.
#[test]
fn get_attribute_value_get_size_success() {
    let f = fixture();
    let attribute_ids = vec![AttributeId::Modulus, AttributeId::PublicExponent];
    let (out, callback) = capture2::<AttributeList, u32>();
    f.client
        .get_attribute_value(SLOT, ObjectHandle::new(20), attribute_ids, callback);

    // The first call asks for the default sizes. The reply says that the buffers
    // were too small, and the lengths are replaced by the unavailable marker.
    let Call::GetAttributeValue { query, .. } = f.mock.last_call() else {
        panic!("a get call");
    };
    let mut requested = parse(&query);
    for i in 0..requested.attributes_size() {
        let attr = requested.mutable_attributes(i).expect("in range");
        attr.set_length(CK_UNAVAILABLE_INFORMATION);
    }
    f.mock.take_get_attribute_value()(requested.serialize(), CKR_BUFFER_TOO_SMALL);

    // The client asks for the sizes: the values are not set.
    let Call::GetAttributeValue { query, .. } = f.mock.last_call() else {
        panic!("a get call");
    };
    let mut requested = parse(&query);
    for i in 0..requested.attributes_size() {
        let attr = requested.mutable_attributes(i).expect("in range");
        assert!(!attr.has_value());
        attr.set_length(get_fake_attribute_size(attr.attr_type()));
    }
    f.mock.take_get_attribute_value()(requested.serialize(), CKR_OK);

    // The client asks again with the new sizes, and each value has that size.
    let Call::GetAttributeValue { query, .. } = f.mock.last_call() else {
        panic!("a get call");
    };
    let mut requested = parse(&query);
    for i in 0..requested.attributes_size() {
        let attr = requested.mutable_attributes(i).expect("in range");
        assert_eq!(attr.length(), get_fake_attribute_size(attr.attr_type()));
        assert_eq!(attr.length() as usize, attr.value().len());
        let value = vec![b'a'; attr.length() as usize];
        attr.set_value(value);
    }
    let reply = requested.serialize();
    f.mock.take_get_attribute_value()(reply.clone(), CKR_OK);

    let (attributes, result_code) = take(&out);
    assert_eq!(result_code, CKR_OK);
    assert_eq!(attributes.serialize(), reply);
}

#[test]
fn set_attribute_value() {
    let f = fixture();
    let attributes = get_fake_attributes(0);
    let (out, callback) = capture1::<u32>();
    f.client
        .set_attribute_value(SLOT, ObjectHandle::new(20), &attributes, callback);

    let Call::SetAttributeValue {
        slot,
        handle,
        attributes: bytes,
    } = f.mock.last_call()
    else {
        panic!("a set call");
    };
    assert_eq!((slot, handle), (SLOT, ObjectHandle::new(20)));
    assert_eq!(parse(&bytes).serialize(), attributes.serialize());

    f.mock.take_set_attribute_value()(300);
    assert_eq!(take(&out), 300);
}

/// The objects are updated from the last one to the first, and the last error is
/// the result.
#[test]
fn set_attribute_value_for_multiple_objects() {
    let f = fixture();
    let attributes = get_fake_attributes(1);
    let (out, callback) = capture1::<u32>();
    f.client.set_attribute_value_for_objects(
        SLOT,
        vec![ObjectHandle::new(20), ObjectHandle::new(30)],
        &attributes,
        callback,
    );

    for expected_handle in [30, 20] {
        let Call::SetAttributeValue {
            handle,
            attributes: bytes,
            ..
        } = f.mock.last_call()
        else {
            panic!("a set call");
        };
        assert_eq!(handle, ObjectHandle::new(expected_handle));
        assert_eq!(parse(&bytes).serialize(), attributes.serialize());
        f.mock.take_set_attribute_value()(CKR_OK);
    }
    assert_eq!(take(&out), CKR_OK);
}

#[test]
fn find_objects() {
    let f = fixture();
    let attributes = get_fake_attributes(2);
    let (out, callback) = capture2::<Vec<ObjectHandle>, u32>();
    f.client.find_objects(SLOT, &attributes, callback);

    let Call::FindObjects {
        slot,
        attributes: bytes,
    } = f.mock.last_call()
    else {
        panic!("a find call");
    };
    assert_eq!(slot, SLOT);
    assert_eq!(parse(&bytes).serialize(), attributes.serialize());

    let result_handles = vec![
        ObjectHandle::new(20),
        ObjectHandle::new(30),
        ObjectHandle::new(40),
    ];
    f.mock.take_find_objects()(result_handles.clone(), 300);
    assert_eq!(take(&out), (result_handles, 300));
}

#[test]
fn sign() {
    let f = fixture();
    let (out, callback) = capture2::<Vec<u8>, u32>();
    f.client.sign(
        SLOT,
        22,
        &[3, 3, 3, 3],
        ObjectHandle::new(33),
        vec![4, 4, 4, 4],
        callback,
    );

    assert_eq!(
        f.mock.last_call(),
        Call::Sign {
            slot: SLOT,
            mechanism: 22,
            parameter: vec![3, 3, 3, 3],
            key: ObjectHandle::new(33),
            data: vec![4, 4, 4, 4],
        }
    );
    f.mock.take_sign()(vec![5, 5, 5, 5], 66);
    assert_eq!(take(&out), (vec![5, 5, 5, 5], 66));
}

#[test]
fn generate_key_pair() {
    let f = fixture();
    let public_attributes = get_fake_attributes(1);
    let private_attributes = get_fake_attributes(2);
    let (out, callback) = capture3::<ObjectHandle, ObjectHandle, u32>();
    f.client.generate_key_pair(
        SLOT,
        123,
        &[2, 2, 2, 2],
        &public_attributes,
        &private_attributes,
        callback,
    );

    let Call::GenerateKeyPair {
        slot,
        mechanism,
        parameter,
        public,
        private,
    } = f.mock.last_call()
    else {
        panic!("a generate call");
    };
    assert_eq!((slot, mechanism, parameter), (SLOT, 123, vec![2, 2, 2, 2]));
    assert_eq!(parse(&public).serialize(), public_attributes.serialize());
    assert_eq!(parse(&private).serialize(), private_attributes.serialize());

    f.mock.take_generate_key_pair()(ObjectHandle::new(20), ObjectHandle::new(30), 300);
    assert_eq!(
        take(&out),
        (ObjectHandle::new(20), ObjectHandle::new(30), 300)
    );
}

#[test]
fn add_attribute_stores_type_value_and_length() {
    let mut list = AttributeList::default();
    add_attribute(&mut list, CKA_MODULUS, &[1, 2, 3]);
    let attr = &list.attributes()[0];
    assert_eq!(attr.attr_type(), CKA_MODULUS);
    assert_eq!(attr.value(), &[1, 2, 3]);
    assert_eq!(attr.length(), 3);
}

#[test]
fn make_span_gives_native_bytes() {
    assert_eq!(
        make_span(&0x0102_0304u32),
        0x0102_0304u32.to_ne_bytes().to_vec()
    );
    assert_eq!(make_span(&7u8), vec![7]);
    assert_eq!(make_span(&true), vec![1]);
    assert_eq!(make_span(&false), vec![0]);
}

#[test]
fn oversized_length_from_reply_is_refused() {
    let f = fixture();
    let (out, callback) = capture2::<AttributeList, u32>();
    f.client.get_attribute_value(
        SLOT,
        ObjectHandle::new(20),
        vec![AttributeId::Label],
        callback,
    );

    // The first reply says that the buffer was too small. The client then asks for
    // the sizes, and the reply gives a size that is too large.
    f.mock.take_get_attribute_value()(AttributeList::default().serialize(), CKR_BUFFER_TOO_SMALL);
    let mut sizes = AttributeList::default();
    sizes.add_attributes().set_length(MAX_ATTRIBUTE_LENGTH + 1);
    f.mock.take_get_attribute_value()(sizes.serialize(), CKR_OK);
    // The client does not allocate the buffer; it reports a decoding error.
    let (attributes, result_code) = take(&out);
    assert_eq!(result_code, CKR_DBUS_DECODING_ERROR);
    assert_eq!(attributes.attributes_size(), 0);
}
