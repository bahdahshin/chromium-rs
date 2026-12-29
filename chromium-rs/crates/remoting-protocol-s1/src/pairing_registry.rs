// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/pairing_registry.{h,cc}`.
//!
//! The C++ registry is reference counted and posts each request to a delegate
//! task runner, and each callback to the caller's task runner. Here the
//! registry is a handle to shared state that the posted closures keep alive, as
//! the C++ callbacks keep the registry alive. The task runners are the
//! [`SingleThreadTaskRunner`] trait, and the storage is the [`Delegate`] trait.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::strings::base64_encode;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};
use third_party_api::crypto::SecureRandom;

/// Key of the creation time of a pairing, in milliseconds since the Unix epoch.
pub const CREATED_TIME_KEY: &str = "createdTime";
/// Key of the client ID of a pairing.
pub const CLIENT_ID_KEY: &str = "clientId";
/// Key of the client name of a pairing.
pub const CLIENT_NAME_KEY: &str = "clientName";
/// Key of the shared secret of a pairing.
pub const SHARED_SECRET_KEY: &str = "sharedSecret";

/// The length in bytes of the key of a new pairing, before it is base64 encoded.
const KEY_SIZE: usize = 16;

/// Pairing information for a client.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pairing {
    created_time: Time,
    client_name: String,
    client_id: String,
    shared_secret: String,
}

impl Pairing {
    /// Creates a pairing with the given fields.
    pub fn new(
        created_time: Time,
        client_name: &str,
        client_id: &str,
        shared_secret: &str,
    ) -> Self {
        Self {
            created_time,
            client_name: client_name.to_string(),
            client_id: client_id.to_string(),
            shared_secret: shared_secret.to_string(),
        }
    }

    /// Creates a pairing for a new client, with a random client ID and a random
    /// shared secret. `clock` gives the creation time and `rng` is the random
    /// number generator, which is a trait because BoringSSL is not ported. The
    /// client ID is drawn first.
    pub fn create(client_name: &str, clock: &dyn Clock, rng: &dyn SecureRandom) -> Self {
        let created_time = clock.now();
        let client_id = generate_random_v4_lowercase(rng);
        let mut buffer = [0u8; KEY_SIZE];
        rng.fill(&mut buffer);
        let shared_secret = base64_encode(&buffer);
        Self::new(created_time, client_name, &client_id, &shared_secret)
    }

    /// Creates a pairing from its JSON form. The shared secret is optional. If
    /// the form is not valid, the result is an invalid pairing.
    pub fn create_from_value(pairing: &Dict) -> Self {
        let created_time = pairing.get(CREATED_TIME_KEY).and_then(Value::as_double);
        let client_name = pairing.get(CLIENT_NAME_KEY).and_then(Value::as_str);
        let client_id = pairing.get(CLIENT_ID_KEY).and_then(Value::as_str);
        match (created_time, client_name, client_id) {
            (Some(created_time), Some(client_name), Some(client_id)) => {
                let shared_secret = pairing
                    .get(SHARED_SECRET_KEY)
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Self::new(
                    Time::UNIX_EPOCH + TimeDelta::from_micros((created_time * 1000.0) as i64),
                    client_name,
                    client_id,
                    shared_secret,
                )
            }
            // The C++ logs that the format is unexpected.
            _ => Self::default(),
        }
    }

    /// The JSON form of the pairing, which includes the shared secret when it
    /// is not empty.
    pub fn to_value(&self) -> Dict {
        let mut pairing = Dict::new();
        let created_ms = (self.created_time - Time::UNIX_EPOCH).in_micros() as f64 / 1000.0;
        pairing.insert(CREATED_TIME_KEY.to_string(), Value::Double(created_ms));
        pairing.insert(
            CLIENT_NAME_KEY.to_string(),
            Value::String(self.client_name.clone()),
        );
        pairing.insert(
            CLIENT_ID_KEY.to_string(),
            Value::String(self.client_id.clone()),
        );
        if !self.shared_secret.is_empty() {
            pairing.insert(
                SHARED_SECRET_KEY.to_string(),
                Value::String(self.shared_secret.clone()),
            );
        }
        pairing
    }

    /// Whether the pairing has a client ID. The shared secret is optional: it is
    /// empty on Windows, where the privileged registry key is only read by the
    /// elevated host process.
    pub fn is_valid(&self) -> bool {
        !self.client_id.is_empty()
    }

    /// The creation time.
    pub fn created_time(&self) -> Time {
        self.created_time
    }

    /// The client ID.
    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    /// The client name.
    pub fn client_name(&self) -> &str {
        &self.client_name
    }

    /// The shared secret.
    pub fn shared_secret(&self) -> &str {
        &self.shared_secret
    }
}

/// `base::Uuid::GenerateRandomV4().AsLowercaseString()`: a version 4 UUID from
/// 16 random bytes, formatted in lowercase.
fn generate_random_v4_lowercase(rng: &dyn SecureRandom) -> String {
    let mut bytes = [0u8; 16];
    rng.fill(&mut bytes);
    let mut first_bytes = [0u8; 8];
    let mut second_bytes = [0u8; 8];
    first_bytes.copy_from_slice(&bytes[..8]);
    second_bytes.copy_from_slice(&bytes[8..]);
    let mut first = u64::from_le_bytes(first_bytes);
    let mut second = u64::from_le_bytes(second_bytes);
    // Version 4, as described in RFC 4122, section 4.4.
    first &= 0xffff_ffff_ffff_0fff;
    first |= 0x0000_0000_0000_4000;
    // The variant is 0b10, as described in RFC 9562, section 5.4.
    second &= 0x3fff_ffff_ffff_ffff;
    second |= 0x8000_0000_0000_0000;
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        first >> 32,
        (first >> 16) & 0xffff,
        first & 0xffff,
        second >> 48,
        second & 0xffff_ffff_ffff,
    )
}

/// `PairingRegistry::GetCanonicalClientId`: the lowercase form of a UUID in the
/// canonical 8-4-4-4-12 format, in any case. Returns `None` if `client_id` is
/// not such a UUID.
pub fn get_canonical_client_id(client_id: &str) -> Option<String> {
    const UUID_LENGTH: usize = 36;
    if client_id.len() != UUID_LENGTH {
        return None;
    }
    let mut lowercase = String::with_capacity(UUID_LENGTH);
    for (i, c) in client_id.bytes().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if c != b'-' {
                return None;
            }
            lowercase.push('-');
        } else {
            if !c.is_ascii_hexdigit() {
                return None;
            }
            lowercase.push(char::from(c.to_ascii_lowercase()));
        }
    }
    Some(lowercase)
}

/// Stores the pairings. This is the `PairingRegistry::Delegate` interface. Its
/// methods are called on the delegate task runner, one at a time.
pub trait Delegate {
    /// Retrieves all the pairings from persistent storage, each in its JSON form.
    fn load_all(&mut self) -> List;

    /// Deletes all the pairings in persistent storage.
    fn delete_all(&mut self) -> bool;

    /// Retrieves the pairing that has `client_id`. If there is none, the result
    /// is an invalid pairing.
    fn load(&mut self, client_id: &str) -> Pairing;

    /// Saves `pairing` to persistent storage.
    fn save(&mut self, pairing: &Pairing) -> bool;

    /// Deletes the pairing that has `client_id`.
    fn delete(&mut self, client_id: &str) -> bool;
}

/// `base::SingleThreadTaskRunner`: runs the tasks that are posted to it, in
/// order, on one thread.
pub trait SingleThreadTaskRunner {
    /// Whether the caller is on the thread of this runner.
    fn belongs_to_current_thread(&self) -> bool;

    /// Posts `task` to run on the thread of this runner.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

/// A request that is run on the delegate task runner.
type Request = Box<dyn FnOnce()>;

/// The state of a registry. The posted closures keep it alive.
struct Shared {
    /// The task runner of the caller. All public methods are called on it.
    caller_task_runner: Rc<dyn SingleThreadTaskRunner>,
    /// The task runner that runs the blocking calls to the delegate. Only one
    /// call to the delegate runs at a time.
    delegate_task_runner: Rc<dyn SingleThreadTaskRunner>,
    clock: Rc<dyn Clock>,
    random: Rc<dyn SecureRandom>,
    delegate: RefCell<Box<dyn Delegate>>,
    /// The requests to the delegate, in order. The front request is taken out
    /// when it is posted, and it is removed when its callback has run.
    pending_requests: RefCell<VecDeque<Option<Request>>>,
}

/// Holds information about the paired clients, to support PIN-less
/// authentication. A registry is a handle to shared state, so cloning the
/// callbacks keeps the state alive, as the C++ reference count does.
pub struct PairingRegistry {
    shared: Rc<Shared>,
}

impl PairingRegistry {
    /// Creates a registry. The C++ constructor takes the caller's task runner
    /// from `base::SingleThreadTaskRunner::GetCurrentDefault()`, which has no
    /// equivalent here, so the caller's runner is an argument. `clock` gives the
    /// creation time of a new pairing and `random` makes its random values.
    pub fn new(
        caller_task_runner: Rc<dyn SingleThreadTaskRunner>,
        delegate_task_runner: Rc<dyn SingleThreadTaskRunner>,
        clock: Rc<dyn Clock>,
        random: Rc<dyn SecureRandom>,
        delegate: Box<dyn Delegate>,
    ) -> Self {
        Self {
            shared: Rc::new(Shared {
                caller_task_runner,
                delegate_task_runner,
                clock,
                random,
                delegate: RefCell::new(delegate),
                pending_requests: RefCell::new(VecDeque::new()),
            }),
        }
    }

    /// Creates a pairing for a new client and saves it. The save is queued, and
    /// the client is sent the pairing before it has been saved.
    pub fn create_pairing(&self, client_name: &str) -> Pairing {
        debug_assert!(self.shared.caller_task_runner.belongs_to_current_thread());
        let result = Pairing::create(
            client_name,
            self.shared.clock.as_ref(),
            self.shared.random.as_ref(),
        );
        add_pairing(&self.shared, result.clone());
        result
    }

    /// Gets the pairing for `client_id`. If there is none, or the ID is not
    /// valid, `callback` is called with an invalid pairing.
    pub fn get_pairing(&self, client_id: &str, callback: Box<dyn FnOnce(Pairing)>) {
        debug_assert!(self.shared.caller_task_runner.belongs_to_current_thread());
        let Some(canonical_id) = get_canonical_client_id(client_id) else {
            // The C++ logs the invalid ID.
            self.shared
                .caller_task_runner
                .post_task(Box::new(move || callback(Pairing::default())));
            return;
        };
        let wrapped = wrap_get_pairing(Rc::clone(&self.shared), callback);
        let request_shared = Rc::clone(&self.shared);
        service_or_queue_request(
            &self.shared,
            Box::new(move || do_load(request_shared, canonical_id, wrapped)),
        );
    }

    /// Gets all the pairings, with the shared secrets removed. The pairings are
    /// the JSON form of each pairing.
    pub fn get_all_pairings(&self, callback: Box<dyn FnOnce(List)>) {
        debug_assert!(self.shared.caller_task_runner.belongs_to_current_thread());
        let wrapped_shared = Rc::clone(&self.shared);
        let wrapped: Box<dyn FnOnce(List)> = Box::new(move |pairings| {
            invoke_get_all_pairings_callback_and_schedule_next(wrapped_shared, callback, pairings);
        });
        let sanitize: Box<dyn FnOnce(List)> =
            Box::new(move |pairings| sanitize_pairings(wrapped, pairings));
        let request_shared = Rc::clone(&self.shared);
        service_or_queue_request(
            &self.shared,
            Box::new(move || do_load_all(request_shared, sanitize)),
        );
    }

    /// Deletes the pairing with `client_id`. `callback` is called with the result
    /// of saving the new config, which happens even if no pairing matches. If
    /// the ID is not valid, `callback` is called with false.
    pub fn delete_pairing(&self, client_id: &str, callback: Box<dyn FnOnce(bool)>) {
        debug_assert!(self.shared.caller_task_runner.belongs_to_current_thread());
        let Some(canonical_id) = get_canonical_client_id(client_id) else {
            // The C++ logs the invalid ID.
            self.shared
                .caller_task_runner
                .post_task(Box::new(move || callback(false)));
            return;
        };
        let wrapped = wrap_done(Rc::clone(&self.shared), Some(callback));
        let request_shared = Rc::clone(&self.shared);
        service_or_queue_request(
            &self.shared,
            Box::new(move || do_delete(request_shared, canonical_id, wrapped)),
        );
    }

    /// Clears all the pairings from the registry.
    pub fn clear_all_pairings(&self, callback: Box<dyn FnOnce(bool)>) {
        debug_assert!(self.shared.caller_task_runner.belongs_to_current_thread());
        let wrapped = wrap_done(Rc::clone(&self.shared), Some(callback));
        let request_shared = Rc::clone(&self.shared);
        service_or_queue_request(
            &self.shared,
            Box::new(move || do_delete_all(request_shared, wrapped)),
        );
    }
}

/// Wraps `callback` so that it is called with the result of a `get_pairing`
/// request, and then the next request is run.
fn wrap_get_pairing(
    shared: Rc<Shared>,
    callback: Box<dyn FnOnce(Pairing)>,
) -> Box<dyn FnOnce(Pairing)> {
    Box::new(move |pairing| {
        invoke_get_pairing_callback_and_schedule_next(shared, callback, pairing)
    })
}

/// Wraps `callback` so that it is called with the result of a request that
/// returns a success flag, and then the next request is run. `callback` may be
/// `None`.
fn wrap_done(shared: Rc<Shared>, callback: Option<Box<dyn FnOnce(bool)>>) -> Box<dyn FnOnce(bool)> {
    Box::new(move |success| invoke_done_callback_and_schedule_next(shared, callback, success))
}

/// Adds `pairing` to the storage, after the requests that are queued.
fn add_pairing(shared: &Rc<Shared>, pairing: Pairing) {
    let wrapped = wrap_done(Rc::clone(shared), None);
    let request_shared = Rc::clone(shared);
    service_or_queue_request(
        shared,
        Box::new(move || do_save(request_shared, pairing, wrapped)),
    );
}

/// Runs a request now, if no other request is pending, or queues it behind the
/// pending requests.
fn service_or_queue_request(shared: &Rc<Shared>, request: Request) {
    let servicing_request = {
        let mut pending = shared.pending_requests.borrow_mut();
        let servicing_request = !pending.is_empty();
        pending.push_back(Some(request));
        servicing_request
    };
    if !servicing_request {
        service_next_request(shared);
    }
}

/// Posts the front request to the delegate task runner. The request stays in the
/// queue until its callback has run.
fn service_next_request(shared: &Rc<Shared>) {
    let request = shared
        .pending_requests
        .borrow_mut()
        .front_mut()
        .and_then(|slot| slot.take());
    let Some(request) = request else {
        return;
    };
    shared.delegate_task_runner.post_task(request);
}

/// Removes the finished front request, and posts the next one.
fn schedule_next(shared: &Rc<Shared>) {
    let finished = shared.pending_requests.borrow_mut().pop_front();
    drop(finished);
    service_next_request(shared);
}

/// Runs on the delegate task runner: loads the pairing and posts `callback` to
/// the caller's task runner.
fn do_load(shared: Rc<Shared>, client_id: String, callback: Box<dyn FnOnce(Pairing)>) {
    debug_assert!(shared.delegate_task_runner.belongs_to_current_thread());
    let pairing = shared.delegate.borrow_mut().load(&client_id);
    shared
        .caller_task_runner
        .post_task(Box::new(move || callback(pairing)));
}

/// Runs on the delegate task runner: loads all the pairings and posts `callback`
/// to the caller's task runner.
fn do_load_all(shared: Rc<Shared>, callback: Box<dyn FnOnce(List)>) {
    debug_assert!(shared.delegate_task_runner.belongs_to_current_thread());
    let pairings = shared.delegate.borrow_mut().load_all();
    shared
        .caller_task_runner
        .post_task(Box::new(move || callback(pairings)));
}

/// Runs on the delegate task runner: deletes all the pairings and posts the
/// result to the caller's task runner.
fn do_delete_all(shared: Rc<Shared>, callback: Box<dyn FnOnce(bool)>) {
    debug_assert!(shared.delegate_task_runner.belongs_to_current_thread());
    let success = shared.delegate.borrow_mut().delete_all();
    shared
        .caller_task_runner
        .post_task(Box::new(move || callback(success)));
}

/// Runs on the delegate task runner: saves the pairing and posts the result to
/// the caller's task runner.
fn do_save(shared: Rc<Shared>, pairing: Pairing, callback: Box<dyn FnOnce(bool)>) {
    debug_assert!(shared.delegate_task_runner.belongs_to_current_thread());
    let success = shared.delegate.borrow_mut().save(&pairing);
    shared
        .caller_task_runner
        .post_task(Box::new(move || callback(success)));
}

/// Runs on the delegate task runner: deletes the pairing and posts the result to
/// the caller's task runner.
fn do_delete(shared: Rc<Shared>, client_id: String, callback: Box<dyn FnOnce(bool)>) {
    debug_assert!(shared.delegate_task_runner.belongs_to_current_thread());
    let success = shared.delegate.borrow_mut().delete(&client_id);
    shared
        .caller_task_runner
        .post_task(Box::new(move || callback(success)));
}

/// Runs on the caller's task runner: calls `callback`, then runs the next
/// request. The callback runs before the request is removed, as in C++.
fn invoke_done_callback_and_schedule_next(
    shared: Rc<Shared>,
    callback: Option<Box<dyn FnOnce(bool)>>,
    success: bool,
) {
    // CreatePairing has no callback, so the callback may be None.
    if let Some(callback) = callback {
        callback(success);
    }
    schedule_next(&shared);
}

/// Runs on the caller's task runner: calls `callback`, then runs the next
/// request.
fn invoke_get_pairing_callback_and_schedule_next(
    shared: Rc<Shared>,
    callback: Box<dyn FnOnce(Pairing)>,
    pairing: Pairing,
) {
    callback(pairing);
    schedule_next(&shared);
}

/// Runs on the caller's task runner: calls `callback`, then runs the next
/// request.
fn invoke_get_all_pairings_callback_and_schedule_next(
    shared: Rc<Shared>,
    callback: Box<dyn FnOnce(List)>,
    pairings: List,
) {
    callback(pairings);
    schedule_next(&shared);
}

/// Runs on the caller's task runner. Parses each pairing, and passes the list of
/// the pairings without their shared secrets to `callback`. The entries that
/// are not valid pairings are dropped.
fn sanitize_pairings(callback: Box<dyn FnOnce(List)>, pairings: List) {
    let mut sanitized_pairings = List::new();
    for pairing_json in pairings {
        // The C++ logs an entry that is not a dictionary, or not a pairing.
        let Value::Dict(dict) = pairing_json else {
            continue;
        };
        let pairing = Pairing::create_from_value(&dict);
        if !pairing.is_valid() {
            continue;
        }
        // Clear the shared secret and append the pairing data to the list.
        let sanitized_pairing = Pairing::new(
            pairing.created_time(),
            pairing.client_name(),
            pairing.client_id(),
            "",
        );
        sanitized_pairings.push(Value::Dict(sanitized_pairing.to_value()));
    }
    callback(sanitized_pairings);
}

#[cfg(test)]
mod registry_tests {
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, VecDeque};
    use std::rc::Rc;

    use chromium_base::time::TestClock;

    use super::*;

    /// A task runner that either runs each task at once, as the C++
    /// `SynchronousPairingRegistry` does, or queues the tasks until `run_all`.
    struct FakeTaskRunner {
        synchronous: bool,
        queue: RefCell<VecDeque<Box<dyn FnOnce()>>>,
    }

    impl FakeTaskRunner {
        fn synchronous() -> Rc<Self> {
            Rc::new(Self {
                synchronous: true,
                queue: RefCell::new(VecDeque::new()),
            })
        }

        fn queued() -> Rc<Self> {
            Rc::new(Self {
                synchronous: false,
                queue: RefCell::new(VecDeque::new()),
            })
        }

        /// Runs the queued tasks in order, including the tasks they post.
        fn run_all(&self) {
            loop {
                let task = self.queue.borrow_mut().pop_front();
                match task {
                    Some(task) => task(),
                    None => break,
                }
            }
        }
    }

    impl SingleThreadTaskRunner for FakeTaskRunner {
        fn belongs_to_current_thread(&self) -> bool {
            true
        }

        fn post_task(&self, task: Box<dyn FnOnce()>) {
            if self.synchronous {
                task();
            } else {
                self.queue.borrow_mut().push_back(task);
            }
        }
    }

    /// The pairing storage of the tests, which keeps the pairings in memory.
    #[derive(Default)]
    struct MockDelegate {
        pairings: BTreeMap<String, Pairing>,
    }

    impl Delegate for MockDelegate {
        fn load_all(&mut self) -> List {
            self.pairings
                .values()
                .map(|pairing| Value::Dict(pairing.to_value()))
                .collect()
        }

        fn delete_all(&mut self) -> bool {
            self.pairings.clear();
            true
        }

        fn load(&mut self, client_id: &str) -> Pairing {
            self.pairings.get(client_id).cloned().unwrap_or_default()
        }

        fn save(&mut self, pairing: &Pairing) -> bool {
            self.pairings
                .insert(pairing.client_id().to_string(), pairing.clone());
            true
        }

        fn delete(&mut self, client_id: &str) -> bool {
            self.pairings.remove(client_id);
            true
        }
    }

    /// Makes bytes that are different on every call.
    #[derive(Default)]
    struct CountingRandom {
        counter: Cell<u8>,
    }

    impl SecureRandom for CountingRandom {
        fn fill(&self, out: &mut [u8]) {
            for byte in out {
                let next = self.counter.get().wrapping_add(1);
                self.counter.set(next);
                *byte = next;
            }
        }
    }

    fn new_registry(runner: &Rc<FakeTaskRunner>) -> PairingRegistry {
        PairingRegistry::new(
            Rc::clone(runner) as Rc<dyn SingleThreadTaskRunner>,
            Rc::clone(runner) as Rc<dyn SingleThreadTaskRunner>,
            Rc::new(TestClock::default()),
            Rc::new(CountingRandom::default()),
            Box::new(MockDelegate::default()),
        )
    }

    /// Checks that a pairing in the list has the client name and ID, and no
    /// shared secret.
    fn verify_pairing(expected: &Pairing, actual: &Dict) {
        assert_eq!(
            actual.get(CLIENT_NAME_KEY).and_then(Value::as_str),
            Some(expected.client_name())
        );
        assert_eq!(
            actual.get(CLIENT_ID_KEY).and_then(Value::as_str),
            Some(expected.client_id())
        );
        assert!(!actual.contains_key(SHARED_SECRET_KEY));
    }

    #[test]
    fn create_and_get_pairings() {
        let runner = FakeTaskRunner::synchronous();
        let registry = new_registry(&runner);
        let pairing_1 = registry.create_pairing("my_client");
        let pairing_2 = registry.create_pairing("my_client");
        assert_ne!(pairing_1.shared_secret(), pairing_2.shared_secret());

        let secrets: Rc<RefCell<Vec<Pairing>>> = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&secrets);
        registry.get_pairing(
            pairing_1.client_id(),
            Box::new(move |pairing| log.borrow_mut().push(pairing)),
        );
        assert_eq!(secrets.borrow().len(), 1);
        assert_eq!(
            secrets.borrow()[0].shared_secret(),
            pairing_1.shared_secret()
        );

        // The second client is paired with a different shared secret.
        let log = Rc::clone(&secrets);
        registry.get_pairing(
            pairing_2.client_id(),
            Box::new(move |pairing| log.borrow_mut().push(pairing)),
        );
        assert_eq!(secrets.borrow().len(), 2);
        assert_eq!(
            secrets.borrow()[1].shared_secret(),
            pairing_2.shared_secret()
        );
    }

    #[test]
    fn get_all_pairings() {
        let runner = FakeTaskRunner::synchronous();
        let registry = new_registry(&runner);
        let pairing_1 = registry.create_pairing("client1");
        let pairing_2 = registry.create_pairing("client2");

        let received: Rc<RefCell<Option<List>>> = Rc::new(RefCell::new(None));
        let log = Rc::clone(&received);
        registry.get_all_pairings(Box::new(move |pairings| {
            *log.borrow_mut() = Some(pairings);
        }));
        let pairings = received.borrow().clone().unwrap_or_default();
        assert_eq!(pairings.len(), 2);
        let mut dicts: Vec<Dict> = pairings
            .into_iter()
            .filter_map(|value| match value {
                Value::Dict(dict) => Some(dict),
                _ => None,
            })
            .collect();
        // Ordering is not guaranteed, so swap if necessary.
        if dicts[0].get(CLIENT_ID_KEY).and_then(Value::as_str) != Some(pairing_1.client_id()) {
            dicts.swap(0, 1);
        }
        verify_pairing(&pairing_1, &dicts[0]);
        verify_pairing(&pairing_2, &dicts[1]);
    }

    #[test]
    fn delete_pairing() {
        let runner = FakeTaskRunner::synchronous();
        let registry = new_registry(&runner);
        let pairing_1 = registry.create_pairing("client1");
        let pairing_2 = registry.create_pairing("client2");

        let results = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&results);
        registry.delete_pairing(
            pairing_1.client_id(),
            Box::new(move |success| log.borrow_mut().push(success)),
        );
        assert_eq!(*results.borrow(), vec![true]);

        // Re-read the list, and check that it only has the second client.
        let received: Rc<RefCell<Option<List>>> = Rc::new(RefCell::new(None));
        let log = Rc::clone(&received);
        registry.get_all_pairings(Box::new(move |pairings| {
            *log.borrow_mut() = Some(pairings);
        }));
        let pairings = received.borrow().clone().unwrap_or_default();
        assert_eq!(pairings.len(), 1);
        let Some(Value::Dict(remaining)) = pairings.first() else {
            panic!("the remaining pairing is not a dictionary");
        };
        assert_eq!(
            remaining.get(CLIENT_ID_KEY).and_then(Value::as_str),
            Some(pairing_2.client_id())
        );
    }

    #[test]
    fn invalid_client_id() {
        let runner = FakeTaskRunner::synchronous();
        let registry = new_registry(&runner);

        let results = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&results);
        registry.delete_pairing(
            "../tmp/target",
            Box::new(move |success| log.borrow_mut().push(success)),
        );
        assert_eq!(*results.borrow(), vec![false]);

        let pairings: Rc<RefCell<Vec<Pairing>>> = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&pairings);
        registry.get_pairing(
            "../tmp/target",
            Box::new(move |pairing| log.borrow_mut().push(pairing)),
        );
        assert_eq!(pairings.borrow().len(), 1);
        assert!(!pairings.borrow()[0].is_valid());
    }

    #[test]
    fn clear_all_pairings() {
        let runner = FakeTaskRunner::synchronous();
        let registry = new_registry(&runner);
        registry.create_pairing("client1");
        registry.create_pairing("client2");

        let results = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&results);
        registry.clear_all_pairings(Box::new(move |success| log.borrow_mut().push(success)));
        assert_eq!(*results.borrow(), vec![true]);

        // Re-read the list, and check that it is empty.
        let received: Rc<RefCell<Option<List>>> = Rc::new(RefCell::new(None));
        let log = Rc::clone(&received);
        registry.get_all_pairings(Box::new(move |pairings| {
            *log.borrow_mut() = Some(pairings);
        }));
        assert!(received.borrow().clone().unwrap_or_default().is_empty());
    }

    #[test]
    fn serialized_requests() {
        let runner = FakeTaskRunner::queued();
        let registry = new_registry(&runner);
        // Each callback records what it received, so that the order can be
        // checked: pairing names, results, and the number of pairings.
        let events: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let pairing_event = |events: &Rc<RefCell<Vec<String>>>| -> Box<dyn FnOnce(Pairing)> {
            let log = Rc::clone(events);
            Box::new(move |pairing: Pairing| {
                log.borrow_mut()
                    .push(format!("pairing:{}", pairing.client_name()));
            })
        };
        let done_event = |events: &Rc<RefCell<Vec<String>>>| -> Box<dyn FnOnce(bool)> {
            let log = Rc::clone(events);
            Box::new(move |success: bool| log.borrow_mut().push(format!("done:{success}")))
        };
        let all_event = |events: &Rc<RefCell<Vec<String>>>| -> Box<dyn FnOnce(List)> {
            let log = Rc::clone(events);
            Box::new(move |pairings: List| log.borrow_mut().push(format!("all:{}", pairings.len())))
        };

        let pairing_1 = registry.create_pairing("client1");
        let pairing_2 = registry.create_pairing("client2");
        registry.get_pairing(pairing_1.client_id(), pairing_event(&events));
        registry.get_pairing(pairing_2.client_id(), pairing_event(&events));
        registry.delete_pairing(pairing_2.client_id(), done_event(&events));
        registry.get_pairing(pairing_1.client_id(), pairing_event(&events));
        registry.get_pairing(pairing_2.client_id(), pairing_event(&events));
        registry.clear_all_pairings(done_event(&events));
        registry.get_all_pairings(all_event(&events));
        let pairing_3 = registry.create_pairing("client3");
        registry.get_pairing(pairing_3.client_id(), pairing_event(&events));

        // Nothing has run yet, because the requests are queued.
        assert!(events.borrow().is_empty());
        runner.run_all();
        assert_eq!(
            *events.borrow(),
            vec![
                "pairing:client1",
                "pairing:client2",
                "done:true",
                "pairing:client1",
                // The second client was deleted, so it has no pairing.
                "pairing:",
                "done:true",
                "all:0",
                "pairing:client3",
            ]
        );
    }

    #[test]
    fn integer_created_time_is_accepted() {
        let mut value = Pairing::new(Time::UNIX_EPOCH, "name", "id", "secret").to_value();
        value.insert(CREATED_TIME_KEY.to_string(), Value::Int(1000));
        let pairing = Pairing::create_from_value(&value);
        assert!(pairing.is_valid());
        assert_eq!(
            pairing.created_time(),
            Time::UNIX_EPOCH + TimeDelta::from_secs(1)
        );
    }

    #[test]
    fn canonical_client_id_is_lowercase() {
        assert_eq!(
            get_canonical_client_id("0A0B0C0D-1234-4ABC-8DEF-0123456789AB").as_deref(),
            Some("0a0b0c0d-1234-4abc-8def-0123456789ab")
        );
        assert_eq!(get_canonical_client_id("../tmp/target"), None);
    }
}
