// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/memory_coordinator/forwarding_memory_consumer_registry_unittest.cc`.
//!
//! The fixture runs the forwarding registry on its own thread, as the C++ test
//! does with a `base::Thread`. The test thread is the main thread: its
//! [`TaskQueue`] runs the posted registrations and notifications while the test
//! waits, as the C++ `RunLoop` does.

use super::*;
use cc_base_s3::memory_coordinator::{
    ConsumerType, EstimatedMemoryUsage, ExecutionType, InformationRetention,
    ReleaseMemoryDataAccess,
};
use chromium_base::task::TaskQueue;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::{mpsc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// `kTestTraits`: small, no data access, lossless and synchronous.
const TEST_TRAITS: MemoryConsumerTraits = MemoryConsumerTraits {
    consumer_type: ConsumerType::Active,
    estimated_memory_usage: Some(EstimatedMemoryUsage::Small),
    release_memory_data_access: Some(ReleaseMemoryDataAccess::None),
    information_retention: Some(InformationRetention::Lossless),
    execution_type: Some(ExecutionType::Synchronous),
    supports_memory_limit: None,
    in_process: None,
    recreate_memory_cost: None,
};

/// How long a wait for the other thread may take.
const WAIT_LIMIT: Duration = Duration::from_secs(10);

/// The registry of the main thread of the tests.
#[derive(Default)]
struct TestMainRegistry {
    limit: Mutex<MemoryLimit>,
    consumers: Mutex<BTreeMap<u64, Arc<dyn MainThreadConsumer>>>,
}

impl TestMainRegistry {
    fn size(&self) -> usize {
        self.consumers.lock().unwrap().len()
    }

    /// `NotifyUpdateMemoryLimit`: sets the limit, then tells each consumer.
    fn notify_update_memory_limit(&self, limit: MemoryLimit) {
        *self.limit.lock().unwrap() = limit;
        let consumers: Vec<Arc<dyn MainThreadConsumer>> =
            self.consumers.lock().unwrap().values().cloned().collect();
        for consumer in consumers {
            consumer.on_update_memory_limit(limit);
        }
    }

    /// `NotifyReleaseMemory`: tells each consumer to release memory.
    fn notify_release_memory(&self) {
        let consumers: Vec<Arc<dyn MainThreadConsumer>> =
            self.consumers.lock().unwrap().values().cloned().collect();
        for consumer in consumers {
            consumer.on_release_memory();
        }
    }
}

impl MainMemoryConsumerRegistry for TestMainRegistry {
    fn memory_limit(&self) -> MemoryLimit {
        *self.limit.lock().unwrap()
    }

    fn register(
        &self,
        key: u64,
        _name: &str,
        _traits: MemoryConsumerTraits,
        consumer: Arc<dyn MainThreadConsumer>,
    ) {
        self.consumers.lock().unwrap().insert(key, consumer);
    }

    fn unregister(&self, key: u64) {
        self.consumers.lock().unwrap().remove(&key);
    }
}

/// A consumer of the tests. It lives on the forwarding thread.
struct TestMemoryConsumer {
    limit: Cell<MemoryLimit>,
    update_memory_limit_count: Cell<i32>,
    release_memory_count: Cell<i32>,
    unregister_on_release_memory: Cell<bool>,
    registration: RefCell<Option<ConsumerRegistration>>,
}

impl TestMemoryConsumer {
    fn new(
        registry: &ForwardingMemoryConsumerRegistry,
        name: &str,
        check_unregister: CheckUnregister,
    ) -> Rc<Self> {
        let consumer = Rc::new(Self {
            limit: Cell::new(MemoryLimit::default_limit()),
            update_memory_limit_count: Cell::new(0),
            release_memory_count: Cell::new(0),
            unregister_on_release_memory: Cell::new(false),
            registration: RefCell::new(None),
        });
        let as_forwarded: Rc<dyn ForwardedConsumer> = consumer.clone();
        let registration =
            registry.register_consumer(name, TEST_TRAITS, &as_forwarded, check_unregister);
        *consumer.registration.borrow_mut() = Some(registration);
        consumer
    }

    fn memory_limit(&self) -> MemoryLimit {
        self.limit.get()
    }

    fn update_memory_limit_count(&self) -> i32 {
        self.update_memory_limit_count.get()
    }

    fn release_memory_count(&self) -> i32 {
        self.release_memory_count.get()
    }

    /// Unregisters this consumer the next time it is asked to release memory.
    fn unregister_on_release_memory(&self) {
        self.unregister_on_release_memory.set(true);
    }
}

impl ForwardedConsumer for TestMemoryConsumer {
    fn is_passive(&self) -> bool {
        false
    }

    fn update_memory_limit(&self, limit: MemoryLimit) {
        self.limit.set(limit);
        self.update_memory_limit_count
            .set(self.update_memory_limit_count.get() + 1);
    }

    fn release_memory(&self) {
        self.release_memory_count
            .set(self.release_memory_count.get() + 1);
        if self.unregister_on_release_memory.get() {
            // The registration is dropped while the consumer runs. The
            // `RefCell` that holds it is not borrowed by anything else.
            *self.registration.borrow_mut() = None;
        }
    }
}

/// The state of the forwarding thread.
#[derive(Default)]
struct ForwardingThreadState {
    registry: Option<ForwardingMemoryConsumerRegistry>,
    consumers: Vec<Rc<TestMemoryConsumer>>,
    stop: bool,
}

thread_local! {
    static STATE: RefCell<ForwardingThreadState> = RefCell::new(ForwardingThreadState::default());
}

/// The fixture of the tests: the main thread, the forwarding thread, and the
/// registry of the main thread.
struct Fixture {
    main_queue: TaskQueue,
    main_registry: Arc<TestMainRegistry>,
    forward_poster: RemotePoster,
    thread: Option<JoinHandle<()>>,
}

/// The feature overrides of the tests: no consumer is disabled.
fn no_overrides(_name: &str) -> bool {
    false
}

/// The feature overrides of one test: the consumer "disabled_consumer" is off.
fn disables_one_consumer(name: &str) -> bool {
    name == "disabled_consumer"
}

impl Fixture {
    /// `SetUp`: starts the forwarding thread, and creates its registry.
    fn new() -> Self {
        Self::with_overrides(no_overrides)
    }

    /// `SetUp` with the consumers that `is_disabled` disables.
    fn with_overrides(is_disabled: fn(&str) -> bool) -> Self {
        let main_queue = TaskQueue::default();
        let main_registry = Arc::new(TestMainRegistry::default());
        let (ready_tx, ready_rx) = mpsc::channel();
        let main_poster = main_queue.remote_poster();
        let main: Arc<dyn MainMemoryConsumerRegistry> = main_registry.clone();
        let thread = thread::Builder::new()
            .name("ForwardingThread".to_string())
            .spawn(move || {
                // Registries and consumers are thread-local, as in the C++.
                let queue = TaskQueue::default();
                let forward_poster = queue.remote_poster();
                STATE.with(|state| {
                    state.borrow_mut().registry = Some(ForwardingMemoryConsumerRegistry::new(
                        main,
                        main_poster,
                        forward_poster.clone(),
                        Box::new(is_disabled),
                    ));
                });
                let _ = ready_tx.send(forward_poster);
                while !STATE.with(|state| state.borrow().stop) {
                    queue.run_until_remote_task(Duration::from_millis(5));
                }
            })
            .expect("the forwarding thread starts");
        let forward_poster = ready_rx
            .recv_timeout(WAIT_LIMIT)
            .expect("the forwarding thread is ready");
        Self {
            main_queue,
            main_registry,
            forward_poster,
            thread: Some(thread),
        }
    }

    /// Runs `f` on the forwarding thread, and returns its result. Tasks posted
    /// to the main thread in the meantime are run.
    fn on_forwarding<T: Send + 'static>(&self, f: impl FnOnce() -> T + Send + 'static) -> T {
        let (done_tx, done_rx) = mpsc::channel();
        self.forward_poster.post(move || {
            let _ = done_tx.send(f());
        });
        let mut result = None;
        assert!(
            self.wait_until(|| {
                result = done_rx.try_recv().ok();
                result.is_some()
            }),
            "the forwarding thread answers"
        );
        result.expect("the forwarding thread answered")
    }

    /// Runs the main thread's tasks until `done` is true, or the time is up.
    fn wait_until(&self, mut done: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        loop {
            if done() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            self.main_queue
                .run_until_remote_task(Duration::from_millis(5));
        }
    }

    /// Waits until the main registry contains `size` consumers.
    fn wait_for_main_registry_size(&self, size: usize) -> bool {
        self.wait_until(|| self.main_registry.size() == size)
    }

    /// Adds a consumer on the forwarding thread. Returns its index.
    fn add_consumer(&self, name: &str) -> usize {
        let name = name.to_string();
        self.on_forwarding(move || {
            STATE.with(|state| {
                let mut state = state.borrow_mut();
                let consumer = {
                    let registry = state
                        .registry
                        .as_ref()
                        .expect("the registry exists on this thread");
                    TestMemoryConsumer::new(registry, &name, CheckUnregister::Enabled)
                };
                state.consumers.push(consumer);
                state.consumers.len() - 1
            })
        })
    }

    /// The number of consumers that the forwarding registry has.
    fn forwarding_size(&self) -> usize {
        self.on_forwarding(|| {
            STATE.with(|state| {
                state
                    .borrow()
                    .registry
                    .as_ref()
                    .map_or(0, ForwardingMemoryConsumerRegistry::size_for_testing)
            })
        })
    }
}

impl Drop for Fixture {
    /// `TearDown`: removes the consumers, then the registry, then stops the
    /// forwarding thread.
    fn drop(&mut self) {
        if thread::panicking() {
            return;
        }
        self.on_forwarding(|| {
            let (consumers, registry) = STATE.with(|state| {
                let mut state = state.borrow_mut();
                (std::mem::take(&mut state.consumers), state.registry.take())
            });
            drop(consumers);
            drop(registry);
        });
        self.forward_poster.post(|| {
            STATE.with(|state| state.borrow_mut().stop = true);
        });
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        assert!(self.wait_until(|| self.main_registry.size() == 0));
    }
}

/// The values of one consumer: the limit, and the counts of its notifications.
type ConsumerCounts = (MemoryLimit, i32, i32);

/// The values of the consumer at `index`.
fn counts_of(index: usize) -> ConsumerCounts {
    STATE.with(|state| {
        let state = state.borrow();
        let consumer = &state.consumers[index];
        (
            consumer.memory_limit(),
            consumer.update_memory_limit_count(),
            consumer.release_memory_count(),
        )
    })
}

#[test]
fn register_synchronously() {
    let fixture = Fixture::new();
    fixture.add_consumer("consumer");
    assert_eq!(fixture.forwarding_size(), 1);

    // The consumer is registered asynchronously with the main registry.
    assert!(fixture.wait_for_main_registry_size(1));

    fixture.on_forwarding(|| STATE.with(|state| state.borrow_mut().consumers.clear()));
    assert_eq!(fixture.forwarding_size(), 0);
    assert!(fixture.wait_for_main_registry_size(0));
}

#[test]
fn each_consumer_is_registered_separately() {
    let fixture = Fixture::new();
    fixture.add_consumer("consumer");
    fixture.add_consumer("consumer");
    fixture.add_consumer("other_consumer");
    assert_eq!(fixture.forwarding_size(), 3);
    assert!(fixture.wait_for_main_registry_size(3));

    fixture.on_forwarding(|| {
        STATE.with(|state| {
            state.borrow_mut().consumers.remove(0);
        });
    });
    assert_eq!(fixture.forwarding_size(), 2);
    assert!(fixture.wait_for_main_registry_size(2));
}

#[test]
fn notifications_are_forwarded() {
    let fixture = Fixture::new();
    fixture.add_consumer("consumer");
    fixture.add_consumer("consumer");
    assert!(fixture.wait_for_main_registry_size(2));

    // The notifications are posted to the forwarding thread synchronously, so
    // they are handled before any task posted afterwards.
    fixture
        .main_registry
        .notify_update_memory_limit(MemoryLimit::from_percent(50));
    let counts = fixture.on_forwarding(|| (0..2).map(counts_of).collect::<Vec<ConsumerCounts>>());
    for (limit, update_count, release_count) in counts {
        assert_eq!(limit, MemoryLimit::from_percent(50));
        assert_eq!(update_count, 1);
        assert_eq!(release_count, 0);
    }

    fixture.main_registry.notify_release_memory();
    let counts = fixture.on_forwarding(|| (0..2).map(counts_of).collect::<Vec<ConsumerCounts>>());
    for (_, update_count, release_count) in counts {
        assert_eq!(update_count, 1);
        assert_eq!(release_count, 1);
    }
}

#[test]
fn initial_limit_is_received_asynchronously() {
    let fixture = Fixture::new();
    fixture
        .main_registry
        .notify_update_memory_limit(MemoryLimit::from_percent(50));

    // The consumer starts with the default limit...
    let before = fixture.on_forwarding(|| {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            let consumer = {
                let registry = state
                    .registry
                    .as_ref()
                    .expect("the registry exists on this thread");
                TestMemoryConsumer::new(registry, "consumer", CheckUnregister::Enabled)
            };
            state.consumers.push(consumer);
        });
        counts_of(0)
    });
    assert_eq!(before, (MemoryLimit::default_limit(), 0, 0));

    // ... and learns about the current limit once it is registered with the main
    // registry.
    assert!(fixture.wait_for_main_registry_size(1));
    assert_eq!(
        fixture.on_forwarding(|| counts_of(0)),
        (MemoryLimit::from_percent(50), 1, 0)
    );
}

#[test]
fn unregister_during_notification() {
    let fixture = Fixture::new();
    let index = fixture.add_consumer("consumer");
    assert!(fixture.wait_for_main_registry_size(1));

    fixture.on_forwarding(move || {
        STATE.with(|state| state.borrow().consumers[index].unregister_on_release_memory());
    });

    fixture.main_registry.notify_release_memory();
    let (release_count, forwarding_size) = fixture.on_forwarding(move || {
        let release_count =
            STATE.with(|state| state.borrow().consumers[index].release_memory_count());
        let size = STATE.with(|state| {
            state
                .borrow()
                .registry
                .as_ref()
                .map_or(0, ForwardingMemoryConsumerRegistry::size_for_testing)
        });
        (release_count, size)
    });
    assert_eq!(release_count, 1);
    assert_eq!(forwarding_size, 0);
    assert!(fixture.wait_for_main_registry_size(0));
}

#[test]
fn destroy_registry_before_consumers() {
    let fixture = Fixture::new();
    fixture.on_forwarding(|| {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            let consumer = {
                let registry = state
                    .registry
                    .as_ref()
                    .expect("the registry exists on this thread");
                TestMemoryConsumer::new(registry, "consumer", CheckUnregister::Disabled)
            };
            state.consumers.push(consumer);
        });
    });
    assert!(fixture.wait_for_main_registry_size(1));

    // The remaining consumers are unregistered, which also destroys their
    // asynchronous registrations.
    fixture.on_forwarding(|| {
        let registry = STATE.with(|state| state.borrow_mut().registry.take());
        drop(registry);
    });
    assert!(fixture.wait_for_main_registry_size(0));
}

/// A consumer that a feature override disables is not forwarded, and it gets
/// no notification. The other consumers are forwarded as usual.
#[test]
fn disabled_consumer_is_not_forwarded() {
    let fixture = Fixture::with_overrides(disables_one_consumer);
    fixture.add_consumer("disabled_consumer");
    fixture.add_consumer("consumer");
    assert_eq!(fixture.forwarding_size(), 1);
    assert!(fixture.wait_for_main_registry_size(1));

    fixture
        .main_registry
        .notify_update_memory_limit(MemoryLimit::from_percent(50));
    let counts = fixture.on_forwarding(|| (0..2).map(counts_of).collect::<Vec<ConsumerCounts>>());
    assert_eq!(counts[0], (MemoryLimit::default_limit(), 0, 0));
    assert_eq!(counts[1], (MemoryLimit::from_percent(50), 1, 0));
}
